// Everything that talks to Mutter about the pointer lives here, because these
// APIs differ between GNOME releases.

import Clutter from 'gi://Clutter';
import Meta from 'gi://Meta';

// Hides the native pointer without the seat losing its pointer focus.
export class NativePointer {
    constructor() {
        this._seat = Clutter.get_default_backend().get_default_seat();
        this.tracker = global.backend.get_cursor_tracker?.() ??
            Meta.CursorTracker.get_for_display(global.display);
        this._hidden = false;
        // Also needed for get_sprite() to report the shape while hidden.
        this._seat.inhibit_unfocus();
    }

    hide() {
        if (this._hidden)
            return;
        this._hidden = true;
        if (this.tracker.inhibit_cursor_visibility) { // GNOME 49+
            this.tracker.inhibit_cursor_visibility();
            return;
        }
        this.tracker.set_pointer_visible(false);
        // Before 49 Mutter shows the pointer again on its own, e.g. after touch.
        this._visibilityId = this.tracker.connect('visibility-changed', () => {
            if (this.tracker.get_pointer_visible())
                this.tracker.set_pointer_visible(false);
        });
    }

    show() {
        if (!this._hidden)
            return;
        this._hidden = false;
        if (this.tracker.uninhibit_cursor_visibility) {
            this.tracker.uninhibit_cursor_visibility();
            return;
        }
        this.tracker.disconnect(this._visibilityId);
        this._visibilityId = 0;
        this.tracker.set_pointer_visible(true);
    }

    // 'hidden' when the app hides its cursor, 'special' for shapes that carry
    // information (text, resize, move, crosshair), otherwise 'normal'.
    shape() {
        const sprite = this.tracker.get_sprite();
        if (!sprite)
            return 'hidden';
        const [x, y] = this.tracker.get_hot();
        const [fx, fy] = [x / sprite.get_width(), y / sprite.get_height()];
        // Arrows and hands point with their upper edge, the others are centred.
        return fx > 0.3 && fx < 0.7 && fy > 0.3 && fy < 0.7 ? 'special' : 'normal';
    }

    destroy() {
        this.show();
        this._seat.uninhibit_unfocus();
    }
}

// Reports pointer position, buttons and scrolling, wherever the pointer is.
//
// Mutter does not hand events that go to Wayland windows to extensions.
// Position and buttons can be polled. Scrolling can't, so over windows it is
// inferred: the seat saw input, the last device was a mouse or touchpad, and
// yet neither the position nor a button changed.
export class PointerInput {
    constructor(tracker) {
        this._tracker = tracker;
        this._monitor = global.backend.get_core_idle_monitor();
        this._lastInput = 0;
        this._explainedAt = 0;
        this._candidates = [];
        this._scrollUntil = 0;
        this._device = null;
        this._deviceId = global.backend.connect('last-device-changed',
            (_backend, device) => (this._device = device.get_device_type()));

        // Mutter's native backend reports the middle and right button masks
        // swapped. Real press events, seen over the shell, confirm or fix this.
        this._swapped = Meta.is_wayland_compositor?.() ?? true;
        this.scrollDirection = 1;
        this._filterId = Clutter.Event.add_filter(null, event => {
            this._onStageEvent(event);
            return Clutter.EVENT_PROPAGATE;
        });

        const [point, mods] = tracker.get_pointer();
        this.x = point.x;
        this.y = point.y;
        this.buttons = this._decode(mods);
    }

    get isTouch() {
        return this._device === Clutter.InputDeviceType.TOUCHSCREEN_DEVICE;
    }

    _decode(mods) {
        const second = !!(mods & Clutter.ModifierType.BUTTON2_MASK);
        const third = !!(mods & Clutter.ModifierType.BUTTON3_MASK);
        return {
            left: !!(mods & Clutter.ModifierType.BUTTON1_MASK),
            middle: this._swapped ? third : second,
            right: this._swapped ? second : third,
        };
    }

    _onStageEvent(event) {
        const type = event.type();
        if (type === Clutter.EventType.SCROLL) {
            let dy = 0;
            const direction = event.get_scroll_direction();
            if (direction === Clutter.ScrollDirection.SMOOTH)
                [, dy] = event.get_scroll_delta();
            else if (direction === Clutter.ScrollDirection.UP)
                dy = -1;
            else if (direction === Clutter.ScrollDirection.DOWN)
                dy = 1;
            if (dy !== 0)
                this.scrollDirection = Math.sign(dy);
            this._stageScroll = true;
        } else if (type === Clutter.EventType.BUTTON_PRESS) {
            const button = event.get_button();
            const [, mods] = this._tracker.get_pointer();
            const second = !!(mods & Clutter.ModifierType.BUTTON2_MASK);
            const third = !!(mods & Clutter.ModifierType.BUTTON3_MASK);
            if (button !== Clutter.BUTTON_PRIMARY && second !== third)
                this._swapped = (button === Clutter.BUTTON_SECONDARY) === second;
        }
    }

    // now: milliseconds. Returns what changed since the last call.
    poll(now) {
        const [point, mods] = this._tracker.get_pointer();
        const dx = point.x - this.x, dy = point.y - this.y;
        this.x = point.x;
        this.y = point.y;
        const old = this.buttons;
        this.buttons = this._decode(mods);
        const pressed = ['left', 'right', 'middle'].find(b => this.buttons[b] && !old[b]);
        const released = ['left', 'right', 'middle'].some(b => !this.buttons[b] && old[b]);

        this._detectScroll(now, dx !== 0 || dy !== 0 || !!pressed || released);
        return {dx, dy, pressed, released, scrolling: now < this._scrollUntil};
    }

    _detectScroll(now, explained) {
        const input = now - this._monitor.get_idletime();
        const isNew = input > this._lastInput + 3;
        if (isNew)
            this._lastInput = input;

        if (this._stageScroll) {
            this._stageScroll = false;
            this._candidates = [];
            this._scrollUntil = now + 380;
            return;
        }
        if (explained || this.buttons.left || this.buttons.middle || this.buttons.right) {
            this._candidates = [];
            this._explainedAt = now;
            this._scrollUntil = Math.min(this._scrollUntil, now + 60);
            return;
        }

        // The position can run slightly ahead of the event that moved it, so
        // input right after a movement still belongs to that movement.
        if (isNew && input - this._explainedAt > 60 && !this._atScreenEdge())
            this._candidates.push(input);
        this._candidates = this._candidates.filter(t => now - t < 260);
        if (!this._candidates.length)
            return;

        const {POINTER_DEVICE, TOUCHPAD_DEVICE} = Clutter.InputDeviceType;
        if (this._device !== null && this._device !== POINTER_DEVICE && this._device !== TOUCHPAD_DEVICE) {
            this._candidates = [];
            return;
        }
        // One wheel notch is enough for a mouse. A touchpad also reports resting
        // fingers and taps, so it takes a short burst. The delay gives Mutter
        // time to announce that the input came from the keyboard instead.
        const needed = this._device === POINTER_DEVICE ? 1 : 4;
        if (this._candidates.length >= needed && now - this._candidates[0] > 100)
            this._scrollUntil = now + 380;
    }

    // Pushing the mouse against the edge produces input without movement.
    _atScreenEdge() {
        const {x, y} = this;
        return x < 1 || y < 1 || x > global.screen_width - 2 || y > global.screen_height - 2;
    }

    destroy() {
        global.backend.disconnect(this._deviceId);
        Clutter.Event.remove_filter(this._filterId);
    }
}
