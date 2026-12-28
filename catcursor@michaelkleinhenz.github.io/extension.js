import GLib from 'gi://GLib';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension, InjectionManager} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as Volume from 'resource:///org/gnome/shell/ui/status/volume.js';

import {
    ANIMATIONS, BODY, DURATION, EXTENT, HOLD, HOTSPOT_RADIUS,
    easing, hotspotOffset, mix, paintFrame, paintHotspot,
} from './cat.js';
import {ShakeDetector} from './gestures.js';
import {Leash} from './leash.js';
import {NativePointer, PointerInput} from './system.js';

const TAU = 2 * Math.PI;
const UNITS_PER_HEIGHT = 1.35;  // the standing cat is this many units tall
const SIT_AFTER = 4;            // s without pointer activity
const SLEEP_AFTER = 4;          // s of lying down
const LIVE_INTERVAL = 16;       // ms between steps while something happens
const CALM_INTERVAL = 80;       // ... and while the cat rests
const WALK_AROUND = 5;          // rad/s around the pointer, near screen edges
const LOADING_LIMIT = 15;       // s, in case an app never reports it is ready

const seconds = () => GLib.get_monotonic_time() / 1e6;

class CatCursor {
    constructor(settings) {
        this._settings = settings;
        this._pointer = new NativePointer();
        this._input = new PointerInput(this._pointer.tracker);
        this._shake = new ShakeDetector();
        this._leash = new Leash();
        this._idleMonitor = global.backend.get_core_idle_monitor();

        this._now = seconds();
        this._state = 'idle';
        this._since = this._now;      // when the state began
        this._lastActive = this._now; // last pointer activity
        this._lastMove = 0;
        this._lastDraw = 0;
        this._speed = 0;
        this._track = {x: 0, y: 0};   // recent movement, for the heading
        this._heading = this._headingGoal = Math.PI * 0.75;
        this._pose = null;
        this._phase = 0;
        this._roll = 0;
        this._meowUntil = 0;
        this._since2 = 0;             // when a held button was last seen down
        this._starting = new Map();
        this._suspended = false;
        this._meow = GLib.get_language_names()[0].startsWith('de') ? 'MIAU!' : 'MEOW!';

        this._area = new St.DrawingArea({reactive: false, visible: false, name: 'catCursor'});
        this._area.connect('repaint', () => this._paint());
        this._dotArea = new St.DrawingArea({reactive: false, visible: false, name: 'catCursorDot'});
        this._dotArea.connect('repaint', () => this._paintDot());
        // Directly on the stage, because menus raise themselves within uiGroup.
        global.stage.add_child(this._area);
        global.stage.add_child(this._dotArea);
        global.stage.connectObject('child-added', (stage, child) => {
            if (child !== this._area && child !== this._dotArea) {
                stage.set_child_above_sibling(this._area, null);
                stage.set_child_above_sibling(this._dotArea, null);
            }
        }, this);

        this._settings.connectObject('changed', () => this._loadSettings(), this);
        St.ThemeContext.get_for_stage(global.stage).connectObject(
            'notify::scale-factor', () => this._loadSettings(), this);
        this._loadSettings();

        // The position follows every pointer event directly, so the cat moves in
        // step with the screen, independent of the behaviour timer.
        this._pointer.tracker.connectObject(
            'cursor-changed', () => this._updateVisibility(),
            'position-invalidated', () => this._place(), this);
        Shell.AppSystem.get_default().connectObject('app-state-changed',
            (_system, app) => this._onAppState(app), this);
        this._watchVolume();

        this._updateVisibility();
        this._goLive();
    }

    /* ---- surroundings ---- */

    _loadSettings() {
        const s = this._settings;
        this._coat = s.get_string('coat');
        this._dot = s.get_boolean('show-hotspot');
        this._system = s.get_boolean('show-system-pointer');
        this._special = s.get_boolean('show-special-pointers');
        this._hideFullscreen = s.get_boolean('hide-in-fullscreen');
        this._reactToShake = s.get_boolean('react-to-shake');
        this._restDelay = s.get_int('rest-delay');

        this._scale = St.ThemeContext.get_for_stage(global.stage).scale_factor;
        this._unit = s.get_int('size') * this._scale / UNITS_PER_HEIGHT;
        this._distance = s.get_int('distance') * this._scale;
        this._origin = {
            x: Math.ceil(EXTENT.side * this._unit),
            y: Math.ceil(EXTENT.up * this._unit),
        };
        this._area.set_size(2 * this._origin.x, this._origin.y + Math.ceil(EXTENT.down * this._unit));
        this._dotSize = Math.ceil(HOTSPOT_RADIUS * this._unit) + 1;
        this._dotArea.set_size(2 * this._dotSize, 2 * this._dotSize);
        this._place();
        this._area.queue_repaint();
        this._dotArea.queue_repaint();
        // Wake up, in case the cat rests and has to move or change its looks.
        if (this._interval)
            this._goLive();
    }

    _watchVolume() {
        this._mixer = Volume.getMixerControl();
        const follow = () => {
            this._sink?.disconnectObject(this);
            this._sink = this._mixer.get_default_sink();
            this._volume = this._readVolume();
            this._sink?.connectObject('notify::volume', () => this._onVolume(),
                'notify::is-muted', () => this._onVolume(), this);
        };
        this._mixer.connectObject('default-sink-changed', follow, this);
        follow();
    }

    _readVolume() {
        return !this._sink || this._sink.is_muted
            ? 0 : Math.min(1.5, this._sink.volume / this._mixer.get_vol_max_norm());
    }

    _onVolume() {
        const volume = this._readVolume();
        if (Math.abs(volume - this._volume) < 0.002)
            return;
        this._volume = volume;
        this._meowUntil = seconds() + 0.9;
        this._goLive();
    }

    _onAppState(app) {
        if (app.state === Shell.AppState.STARTING)
            this._starting.set(app.get_id(), seconds());
        else
            this._starting.delete(app.get_id());
        this._goLive();
    }

    // Hide the cat while the screenshot tool takes its picture.
    setSuspended(suspended) {
        this._suspended = suspended;
        this._updateVisibility();
    }

    _monitor() {
        const {x, y} = this._input;
        return Main.layoutManager.monitors.find(m =>
            x >= m.x && x < m.x + m.width && y >= m.y && y < m.y + m.height);
    }

    _updateVisibility() {
        const shape = this._pointer.shape();
        let visible = !this._suspended && shape !== 'hidden' && !this._input.isTouch &&
            !Main.magnifier.isActive(); // the magnifier draws its own pointer
        if (visible && this._hideFullscreen) {
            visible = !this._monitor()?.inFullscreen || Main.overview.visible;
        }
        const native = !visible || this._system || (this._special && shape === 'special');
        if (native)
            this._pointer.show();
        else
            this._pointer.hide();
        this._area.visible = visible;
        this._dotArea.visible = visible && this._dot && !native;
    }

    /* ---- clock ---- */

    // Two gears: a fast timer while something happens, a slow one while the cat
    // rests. Any input shifts back up through the idle monitor.
    _setTimer(interval) {
        if (this._interval === interval)
            return;
        if (this._timerId)
            GLib.source_remove(this._timerId);
        this._interval = interval;
        this._timerId = interval && GLib.timeout_add(GLib.PRIORITY_DEFAULT, interval, () => {
            this._tick();
            return GLib.SOURCE_CONTINUE;
        });
    }

    _goLive() {
        this._liveUntil = seconds() + 0.6;
        this._stopWatching();
        this._setTimer(LIVE_INTERVAL);
    }

    _goCalm() {
        this._setTimer(CALM_INTERVAL);
        this._watchId ||= this._idleMonitor.add_user_active_watch(() => {
            this._watchId = 0; // fires once and is gone
            this._goLive();
        });
    }

    _stopWatching() {
        if (this._watchId)
            this._idleMonitor.remove_watch(this._watchId);
        this._watchId = 0;
    }

    /* ---- behaviour ---- */

    _enter(state) {
        this._state = state;
        this._since = this._now;
        if (this._pose) {
            // Forget full turns so that nothing unwinds while blending.
            this._pose.yaw -= Math.round(this._pose.yaw / TAU) * TAU;
            this._pose.pitch -= Math.round(this._pose.pitch / TAU) * TAU;
        }
    }

    _tick() {
        const now = seconds();
        const dt = Math.min(0.1, Math.max(0.001, now - this._now));
        this._now = now;

        const input = this._input.poll(now * 1000);
        const moved = input.dx !== 0 || input.dy !== 0;
        this._followMovement(input, moved, dt);
        const held = Object.values(this._input.buttons).some(b => b);
        if (moved || held || input.released || input.scrolling)
            this._lastActive = now;

        this._updateVisibility();
        this._decide(input, moved, held);
        this._keepDistance(dt);
        this._turn(dt);
        this._place();

        // Advance the walk and roll cycles.
        const stride = this._speed / this._unit;
        this._phase += dt * TAU * (this._state === 'run'
            ? Math.min(3.4, 1.6 + stride * 0.05) : Math.min(2.8, 0.8 + stride * 0.35));
        if (this._state === 'roll') {
            if (input.scrolling)
                this._roll += dt * 11 * this._input.scrollDirection;
            else
                this._finishRoll(dt);
        }

        const calm = ['sit', 'lie', 'sleep'].includes(this._state);
        const wait = calm ? 0.06 : this._state === 'idle' || this._state === 'loading' ? 0.03 : 0.012;
        if (this._area.visible && now - this._lastDraw >= wait)
            this._advancePose();

        if (moved || !calm)
            this._liveUntil = now + 0.6;
        if (now < this._liveUntil)
            this._stopWatching();
        else
            this._goCalm();
        this._setTimer(now < this._liveUntil ? LIVE_INTERVAL : CALM_INTERVAL);
    }

    _followMovement(input, moved, dt) {
        const distance = Math.hypot(input.dx, input.dy);
        this._speed += (distance / dt - this._speed) * easing.blend(dt, 14);
        if (!moved)
            return;
        this._lastMove = this._now;

        const keep = Math.exp(-distance / (14 * this._scale));
        this._track.x = this._track.x * keep + input.dx;
        this._track.y = this._track.y * keep + input.dy;
        if (Math.hypot(this._track.x, this._track.y) > 7 * this._scale)
            this._headingGoal = Math.atan2(this._track.y, this._track.x);
    }

    // Without a distance, the pointer is at the front of the cat. With one, the
    // cat's body is towed around, and it is free to turn on the spot.
    _place() {
        const [point] = this._pointer.tracker.get_pointer();
        this._dotArea.set_position(
            Math.round(point.x) - this._dotSize, Math.round(point.y) - this._dotSize);

        let {x, y} = point;
        if (this._distance > 0) {
            const front = hotspotOffset(this._heading);
            this._leash.follow(point, this._leashLength());
            x = this._leash.x + (front.x - BODY.x) * this._unit;
            y = this._leash.y + (front.y - BODY.y) * this._unit;
        }
        this._area.set_position(Math.round(x) - this._origin.x, Math.round(y) - this._origin.y);
    }

    // From the pointer to the middle of the cat; the setting counts to its fur.
    _leashLength() {
        return this._distance + BODY.radius * this._unit;
    }

    _keepDistance(dt) {
        const monitor = this._distance > 0 && this._area.visible && this._monitor();
        if (!monitor)
            return;
        const margin = BODY.radius * this._unit;
        const direction = this._leash.stayInside(this._input, this._leashLength(), {
            left: monitor.x + margin, right: monitor.x + monitor.width - margin,
            top: monitor.y + margin, bottom: monitor.y + monitor.height - margin,
        }, WALK_AROUND * dt);
        if (direction !== null) {
            this._lastMove = this._now;
            this._liveUntil = this._now + 0.6;
            this._speed = Math.max(this._speed, WALK_AROUND * this._leashLength());
            this._headingGoal = direction;
        } else if (this._now - this._lastMove > 0.3) {
            // At rest, the cat watches the pointer.
            this._headingGoal = Math.atan2(this._input.y - this._leash.y, this._input.x - this._leash.x);
        }
    }

    _turn(dt) {
        if (['purr', 'fall', 'roll'].includes(this._state))
            return;
        const diff = Math.atan2(
            Math.sin(this._headingGoal - this._heading), Math.cos(this._headingGoal - this._heading));
        this._heading += diff * easing.blend(dt, 13);
    }

    _finishRoll(dt) {
        const goal = this._input.scrollDirection > 0
            ? Math.ceil(this._roll / TAU - 0.05) * TAU : Math.floor(this._roll / TAU + 0.05) * TAU;
        const step = dt * 11;
        if (Math.abs(goal - this._roll) <= step) {
            this._roll = 0;
            this._enter('idle');
        } else {
            this._roll += Math.sign(goal - this._roll) * step;
        }
    }

    _decide(input, moved, held) {
        const now = this._now, age = now - this._since, state = this._state;
        const resting = state === 'lie' || state === 'sleep';

        const shake = !held && this._reactToShake
            ? this._shake.feed(now * 1000, input.dx / this._scale, input.dy / this._scale) : null;
        if (shake) {
            this._ranOff = 0;
            this._enter(shake === 'hard' ? 'fall' : 'purr');
            return;
        }

        if (input.pressed) {
            this._pressed = input.pressed;
            this._dragged = 0;
            this._enter({left: 'leftPaw', right: 'rightPaw', middle: 'bothPaws'}[input.pressed]);
            return;
        }

        if (held) {
            this._dragged += Math.hypot(input.dx, input.dy);
            if (this._dragged > 10 * this._scale && state !== 'drag')
                this._enter('drag');
            return;
        }

        if (state === 'purr' || state === 'fall') {
            // Moving on purpose ends the show early.
            if (age > 1.3 && moved)
                this._ranOff += Math.hypot(input.dx, input.dy);
            if (age < DURATION[state] && this._ranOff < 160 * this._scale)
                return;
            this._lastActive = now;
        } else if (HOLD[state]) {
            if (this._animationTime() < DURATION[state])
                return;
        } else if (state === 'wake' && age < DURATION.wake && this._speed < 60) {
            return;
        } else if (state === 'roll') {
            return; // ends itself in _finishRoll()
        }

        let next;
        const loading = this._isLoading();
        const quiet = now - this._lastActive;
        if (input.scrolling) {
            next = 'roll';
            this._roll = 0;
        } else if (now - this._lastMove < 0.09) {
            const fast = this._speed / this._scale;
            next = fast > (state === 'run' ? 650 : 950) ? 'run' : 'walk';
            this._stretchLater ||= resting;
        } else if (now < this._meowUntil) {
            next = 'meow';
        } else if (loading) {
            next = 'loading';
        } else if (this._stretchLater) {
            this._stretchLater = false;
            next = 'wake';
        } else if (quiet > this._restDelay + SLEEP_AFTER) {
            next = 'sleep';
        } else if (quiet > this._restDelay) {
            next = 'lie';
        } else if (quiet > SIT_AFTER) {
            next = 'sit';
        } else {
            next = 'idle';
        }
        if (next !== state)
            this._enter(next);
    }

    _isLoading() {
        for (const [id, since] of this._starting) {
            if (this._now - since > LOADING_LIMIT)
                this._starting.delete(id);
        }
        return this._starting.size > 0;
    }

    // While a button is down, its animation waits at the pressed pose.
    _animationTime() {
        const age = this._now - this._since;
        const hold = HOLD[this._state];
        if (!hold)
            return age;
        if (this._input.buttons[this._pressed] && age >= hold) {
            this._since2 = this._now; // still pressed
            return hold;
        }
        if (this._since2 > this._since)
            return hold + (this._now - this._since2);
        return age;
    }

    _advancePose() {
        const dt = Math.min(0.12, this._now - this._lastDraw);
        this._lastDraw = this._now;
        const t = this._animationTime();
        const loading = this._isLoading();
        const ctx = {
            phase: this._phase, roll: this._roll, heading: this._heading,
            clock: this._now % 1000, age: this._now - this._since,
            volume: this._volume, meow: this._meow, loading,
        };
        const goal = ANIMATIONS[this._state](t, ctx);
        const rate = {leftPaw: 40, rightPaw: 32, bothPaws: 32, fall: 34, walk: 26, run: 26, roll: 26}[this._state] ?? 11;
        this._pose = this._pose ? mix(this._pose, goal, easing.blend(dt, rate)) : goal;
        this._frame = {
            pose: this._pose, heading: this._heading, coat: this._coat,
            name: this._state, t, ctx,
        };
        this._area.queue_repaint();
    }

    _paint() {
        const cr = this._area.get_context();
        if (this._frame) {
            cr.translate(this._origin.x, this._origin.y);
            paintFrame(cr, this._unit, {...this._frame, coat: this._coat});
        }
        cr.$dispose();
    }

    _paintDot() {
        const cr = this._dotArea.get_context();
        cr.translate(this._dotSize, this._dotSize);
        cr.scale(this._unit, this._unit);
        paintHotspot(cr);
        cr.$dispose();
    }

    destroy() {
        this._setTimer(0);
        this._stopWatching();
        this._sink?.disconnectObject(this);
        this._mixer.disconnectObject(this);
        Shell.AppSystem.get_default().disconnectObject(this);
        St.ThemeContext.get_for_stage(global.stage).disconnectObject(this);
        this._settings.disconnectObject(this);
        this._pointer.tracker.disconnectObject(this);
        global.stage.disconnectObject(this);
        this._input.destroy();
        this._pointer.destroy();
        this._area.destroy();
        this._dotArea.destroy();
    }
}

export default class CatCursorExtension extends Extension {
    enable() {
        this._cat = new CatCursor(this.getSettings());

        // The screenshot tool freezes the screen as soon as it opens, so the cat
        // has to leave before that.
        const extension = this;
        this._injections = new InjectionManager();
        this._injections.overrideMethod(Main.screenshotUI, 'open', original => async function (...args) {
            extension._cat?.setSuspended(true);
            try {
                return await original.call(this, ...args);
            } finally {
                if (!this.visible)
                    extension._cat?.setSuspended(false);
            }
        });
        Main.screenshotUI.connectObject('closed', () => this._cat?.setSuspended(false), this);
    }

    disable() {
        Main.screenshotUI.disconnectObject(this);
        this._injections.clear();
        this._injections = null;
        this._cat.destroy();
        this._cat = null;
    }
}
