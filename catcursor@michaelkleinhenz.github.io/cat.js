// Draws the cat. It is a tiny 3D skeleton of spheres and capsules, projected
// onto the screen and painted with Cairo, so it can face any direction and any
// two poses can be blended. Nothing in here depends on GNOME Shell.
//
// Local axes: x = forward, y = the cat's side that faces the viewer when it
// looks right, z = up. One unit is roughly the cat's height at the shoulder x2.

const {PI, sin, cos, min, max, abs, hypot, acos, atan2, floor, exp} = Math;
const TAU = 2 * PI;

const CAMERA = 0.46; // camera elevation in radians
const CE = cos(CAMERA);
const SE = sin(CAMERA);

// The standing cat as a circle around its body, seen from its own origin.
export const BODY = {x: 0, y: -0.55, radius: 0.75};

// Canvas around the hotspot, in units: left/right, above, below. Measured over
// all animations and directions (2.15, 2.25, 1.88), plus some room for blending.
export const EXTENT = {side: 2.35, up: 2.45, down: 2.05};

export const COATS = {
    black: {
        fur: [0.075, 0.07, 0.09], rim: [0.27, 0.255, 0.32], ear: [0.36, 0.26, 0.32],
        nose: [0.62, 0.42, 0.47], eye: [0.96, 0.75, 0.25], pupil: [0.06, 0.05, 0.07],
        line: [0.96, 0.75, 0.25], stripe: null, outline: [1, 1, 0.985],
    },
    orange: {
        fur: [0.94, 0.56, 0.2], rim: [0.76, 0.38, 0.1], ear: [0.98, 0.76, 0.62],
        nose: [0.8, 0.36, 0.3], eye: [0.2, 0.13, 0.1], pupil: [1, 1, 1],
        line: [0.25, 0.14, 0.08], stripe: [0.77, 0.37, 0.09], outline: [1, 1, 0.985],
    },
};

/* ------------------------------------------------------------------ poses */

// Every pose is a flat set of numbers, so blending is a plain lerp.
const STAND = {
    hx: -0.25, hz: 0.44, cx: 0.19, cz: 0.45, dx: 0.36, dz: 0.86,
    headYaw: 0, headPitch: 0, headTilt: 0,
    flx: 0.24, fly: 0.12, flz: 0, frx: 0.24, fry: -0.12, frz: 0,
    blx: -0.28, bly: 0.13, blz: 0, brx: -0.28, bry: -0.13, brz: 0,
    tailUp: 0.75, tailCurl: 0.13, tailSway: 0, tailDrop: 0,
    eyes: 1, happy: 0, dizzy: 0, mouth: 0, earBack: 0,
    yaw: 0, pitch: 0, roll: 0, lift: 0, ball: 0,
};

const SIT = {
    ...STAND, hx: -0.17, hz: 0.25, cx: 0.0, cz: 0.5, dx: 0.1, dz: 0.94,
    flx: 0.13, fly: 0.08, frx: 0.13, fry: -0.08,
    blx: 0.03, bly: 0.2, brx: 0.03, bry: -0.2,
    tailUp: -0.12, tailCurl: 0.045, tailSway: 0.075, tailDrop: 0.2,
};

const LIE = {
    ...STAND, hx: -0.24, hz: 0.22, cx: 0.14, cz: 0.21, dx: 0.33, dz: 0.4,
    flx: 0.38, fly: 0.13, frx: 0.38, fry: -0.13,
    blx: -0.1, bly: 0.2, brx: -0.1, bry: -0.2,
    tailUp: -0.3, tailCurl: 0.0, tailSway: 0.3,
};

const STRETCH = {
    ...STAND, hx: -0.27, hz: 0.5, cx: 0.17, cz: 0.23, dx: 0.4, dz: 0.45,
    flx: 0.62, fly: 0.13, frx: 0.62, fry: -0.13,
    tailUp: 1.25, tailCurl: 0.05,
};

const REAR = {
    ...STAND, hx: -0.12, hz: 0.33, cx: -0.02, cz: 0.68, dx: 0.06, dz: 1.1,
    flx: 0.24, fly: 0.42, flz: 0.86, frx: 0.24, fry: -0.42, frz: 0.86,
    blx: -0.06, brx: -0.06, tailUp: -0.1, tailCurl: 0.12,
};

const BACK = {
    ...STAND, roll: PI, hz: 0.36, cz: 0.36, dx: 0.5, dz: 0.4,
    flx: 0.26, frx: 0.2, blx: -0.2, brx: -0.28, flz: -0.17, frz: -0.13, blz: -0.15, brz: -0.17, tailUp: 0.0, tailCurl: 0.0,
    dizzy: 1,
};

const BALL = {
    ...STAND, ball: 1, hx: -0.1, hz: 0.28, cx: 0.06, cz: 0.3, dx: 0.14, dz: 0.36,
    flx: 0.16, fly: 0.1, flz: 0.16, frx: 0.16, fry: -0.1, frz: 0.16,
    blx: 0.02, bly: 0.12, blz: 0.08, brx: 0.02, bry: -0.12, brz: 0.08,
    tailUp: -1.2, tailCurl: -0.42, earBack: 0.7,
};

const clamp01 = v => max(0, min(1, v));
const smooth = v => (v = clamp01(v), v * v * (3 - 2 * v));
// Rises over [a, b], stays, falls over [c, d].
const bump = (t, a, b, c, d) => smooth((t - a) / (b - a)) * (1 - smooth((t - c) / (d - c)));

export function mix(a, b, k) {
    const out = {};
    for (const key in b)
        out[key] = (a[key] ?? b[key]) + (b[key] - (a[key] ?? b[key])) * k;
    return out;
}

const breathe = (pose, t, amount = 0.012) => {
    pose.cz += amount * sin(t * 2.6);
    pose.dz += amount * 1.6 * sin(t * 2.6 - 0.4);
};

// Eyes stay open except for a quick blink every few seconds.
const blink = t => 1 - bump(t % 3.7, 3.4, 3.47, 3.5, 3.6);

// How long each one-shot action lasts, in seconds.
export const HOLD = {leftPaw: 0.22, rightPaw: 0.25, bothPaws: 0.2};

export const DURATION = {
    leftPaw: 0.42, rightPaw: 0.55, bothPaws: 0.62,
    purr: 2.6, fall: 3.6, wake: 0.9,
};

// Each animation maps (seconds since start, context) to a pose.
// ctx.phase is the walk cycle, ctx.roll the roll angle, ctx.clock free-running
// time. While a mouse button is held, the caller keeps t at HOLD[name].
export const ANIMATIONS = {
    idle(t) {
        const p = {...STAND, eyes: blink(t)};
        breathe(p, t);
        p.tailSway = 0.07 * sin(t * 1.9);
        p.headYaw = 0.35 * sin(t * 0.7) * smooth(t - 1);
        return p;
    },
    walk(t, ctx) {
        const p = {...STAND}, w = ctx.phase;
        const step = (name, off) => {
            p[`${name}x`] += 0.15 * cos(w + off);
            p[`${name}z`] = 0.13 * max(0, -sin(w + off));
        };
        step('fl', 0); step('br', 0.4); step('fr', PI); step('bl', PI + 0.4);
        p.hz += 0.02 * cos(2 * w); p.cz -= 0.02 * cos(2 * w);
        p.dz += 0.018 * sin(2 * w);
        p.tailSway = 0.06 * sin(w);
        return p;
    },
    run(t, ctx) {
        const p = {...STAND}, w = ctx.phase, s = sin(w), c = cos(w);
        p.cx = 0.25 + 0.05 * c; p.hx = -0.27 - 0.05 * c;
        p.cz = 0.45 + 0.06 * s; p.hz = 0.46 - 0.05 * s;
        p.dx = 0.5 + 0.04 * c; p.dz = 0.76 + 0.05 * s;
        p.flx = 0.27 + 0.34 * c; p.frx = 0.27 + 0.34 * cos(w - 0.5);
        p.flz = 0.17 * max(0, s) + 0.04; p.frz = 0.17 * max(0, sin(w - 0.5)) + 0.04;
        p.blx = -0.3 - 0.34 * c; p.brx = -0.3 - 0.34 * cos(w - 0.5);
        p.blz = 0.17 * max(0, -s) + 0.04; p.brz = 0.17 * max(0, -sin(w - 0.5)) + 0.04;
        p.lift = 0.06 + 0.06 * c;
        p.tailUp = 0.3 + 0.12 * s; p.tailCurl = 0.03; p.earBack = 0.35;
        return p;
    },
    sit(t) {
        const p = {...SIT, eyes: blink(t)};
        breathe(p, t);
        p.tailSway += 0.05 * sin(t * 1.6);
        p.headYaw = 0.3 * sin(t * 0.8);
        return p;
    },
    loading(t) {
        const p = {...SIT, eyes: blink(t)};
        p.tailSway += 0.055 * sin(t * 4.5);
        p.headTilt = 0.16 * sin(t * 2.2);
        return p;
    },
    lie(t) {
        const p = {...LIE, eyes: 0.55};
        breathe(p, t);
        return p;
    },
    sleep(t) {
        const p = {...LIE, eyes: 0, dz: 0.31, dx: 0.3, flx: 0.24, frx: 0.24, tailSway: 0.36};
        breathe(p, t * 0.7, 0.02);
        return p;
    },
    wake(t) {
        const k = bump(t, 0, 0.3, 0.55, 0.9);
        const p = mix(STAND, STRETCH, k);
        p.eyes = smooth(t / 0.4);
        p.mouth = 0.7 * bump(t, 0.12, 0.3, 0.45, 0.65);
        return p;
    },
    leftPaw(t) {
        const up = bump(t, 0, 0.08, 0.1, 0.19);
        const down = bump(t, 0.1, 0.19, 0.26, 0.42);
        const p = {...STAND};
        p.flx += 0.22 * up + 0.38 * down; p.flz = 0.62 * up + 0.02 * down;
        p.fly += 0.1 * up - 0.06 * down;
        p.dz -= 0.14 * down; p.dx += 0.09 * down; p.cz -= 0.08 * down;
        p.headTilt = 0.12 * up;
        return p;
    },
    rightPaw(t, ctx) {
        const wave = bump(t, 0, 0.12, 0.36, 0.55);
        const p = {...STAND};
        p.hz -= 0.06 * wave; p.cz += 0.07 * wave; p.dz += 0.05 * wave; p.cx -= 0.05 * wave;
        p.frx += 0.26 * wave; p.fry -= 0.26 * wave;
        p.frz = wave * (0.74 + 0.09 * sin((ctx.clock ?? t) * 20));
        p.headTilt = 0.22 * wave;
        return p;
    },
    bothPaws(t) {
        const up = bump(t, 0, 0.14, 0.24, 0.36);
        const down = bump(t, 0.25, 0.37, 0.42, 0.62);
        const p = mix(mix(STAND, REAR, up), {...STRETCH, dz: 0.5, flx: 0.5, frx: 0.5}, down);
        p.lift = 0.12 * bump(t, 0, 0.1, 0.12, 0.26);
        return p;
    },
    drag(t) {
        const p = {...STRETCH};
        p.tailSway = 0.12 * sin(t * 5);
        p.hz += 0.02 * sin(t * 8);
        return p;
    },
    meow(t) {
        const p = {...STAND};
        const open = 0.6 + 0.4 * sin(t * 11);
        p.mouth = open; p.headPitch = 0.34; p.dz += 0.05; p.cz += 0.03;
        p.eyes = 0.85; p.tailUp = 1.05; p.tailSway = 0.05 * sin(t * 6);
        return p;
    },
    purr(t) {
        const p = {...STAND, happy: 1};
        const total = DURATION.purr;
        p.yaw = TAU * smooth((t - 0.15) / (total - 0.4));
        const w = t * 11;
        p.flz = 0.08 * max(0, sin(w)); p.brz = 0.08 * max(0, sin(w));
        p.frz = 0.08 * max(0, -sin(w)); p.blz = 0.08 * max(0, -sin(w));
        p.hx += 0.007 * sin(t * 70); p.cx += 0.007 * sin(t * 70);
        p.headTilt = 0.14 * sin(t * 5);
        p.tailUp = 1.2; p.tailCurl = 0.02; p.tailSway = 0.08 * sin(t * 7);
        return p;
    },
    fall(t, ctx) {
        // Ends up lying across the screen, so the paws stick up visibly.
        const h = ctx.heading ?? 0;
        const side = (cos(h) > 0 ? 0.12 : PI - 0.12) - atan2(sin(h), cos(h));
        // Chase the tail, topple over, lie there seeing stars, get up again.
        if (t < 1.15) {
            const p = ANIMATIONS.run(t, {...ctx, phase: t * 26});
            p.yaw = (3 * TAU + side) * smooth(t / 1.15);
            p.tailSway = 0.25; p.headYaw = 0.5; p.dizzy = smooth(t - 0.4);
            return p;
        }
        const down = smooth((t - 1.15) / 0.28) * (1 - smooth((t - 3.0) / 0.35));
        const p = mix(STAND, BACK, down);
        p.yaw = 3 * TAU + side * (1 - smooth((t - 3.0) / 0.5));
        p.dizzy = 1 - smooth((t - 3.1) / 0.2);
        p.lift = 0.16 * bump(t, 1.15, 1.26, 1.28, 1.43);
        const twitch = 0.05 * down;
        p.flx += twitch * sin(t * 9); p.frx -= twitch * sin(t * 9 + 1);
        p.blx += twitch * sin(t * 8 + 2); p.brx -= twitch * sin(t * 8);
        return p;
    },
    roll(t, ctx) {
        return {...BALL, pitch: ctx.roll};
    },
};

/* ------------------------------------------------------------- projection */

// Where the hotspot sits relative to the cat's own origin on the ground. It is
// always the foremost point in the walking direction (paws when it comes
// towards you, ear tips when it walks away), so the cat never hides the target.
export function hotspotOffset(heading) {
    const away = (1 - sin(heading)) / 2;
    return {
        x: cos(heading) * 0.74,
        y: max(0, sin(heading)) * 0.34 - 1.28 * Math.pow(away, 1.75),
    };
}

function makeProjector(pose, heading) {
    const yaw = heading + pose.yaw;
    const [cy, sy] = [cos(yaw), sin(yaw)];
    const [cp, sp] = [cos(pose.pitch), sin(pose.pitch)];
    const [cr, sr] = [cos(pose.roll), sin(pose.roll)];
    const pivot = 0.3;
    // Direction only (for normals), then position.
    const turn = (x, y, z) => {
        [y, z] = [y * cr - z * sr, y * sr + z * cr];
        [x, z] = [x * cp + z * sp, -x * sp + z * cp];
        return [x * cy - y * sy, x * sy + y * cy, z];
    };
    const dir = (x, y, z) => {
        const [wx, wy, wz] = turn(x, y, z);
        return {x: wx, y: wy * SE - wz * CE, d: wy * CE + wz * SE};
    };
    const at = (x, y, z) => {
        const [wx, wy, wzr] = turn(x, y, z - pivot);
        const wz = wzr + pivot + pose.lift;
        return {x: wx, y: wy * SE - wz * CE, d: wy * CE + wz * SE};
    };
    return {at, dir};
}

/* --------------------------------------------------------------- painting */

const rgb = (cr, c, a = 1) => cr.setSourceRGBA(c[0], c[1], c[2], a);

// Outline of two circles joined by their common tangents.
function capsule(cr, a, b, ra, rb) {
    const dx = b.x - a.x, dy = b.y - a.y, d = hypot(dx, dy);
    cr.newSubPath();
    if (d <= abs(ra - rb) + 1e-4) {
        const big = ra > rb ? a : b;
        cr.arc(big.x, big.y, max(ra, rb), 0, TAU);
    } else {
        const dirn = atan2(dy, dx), k = acos((ra - rb) / d);
        cr.arc(a.x, a.y, ra, dirn + k, dirn - k + TAU);
        cr.arc(b.x, b.y, rb, dirn - k, dirn + k);
    }
    cr.closePath();
}

function polyline(cr, pts, close = false) {
    pts.forEach((p, i) => i ? cr.lineTo(p.x, p.y) : cr.moveTo(p.x, p.y));
    if (close)
        cr.closePath();
}

function buildCat(pose, heading, coat) {
    const {at, dir} = makeProjector(pose, heading);
    const floorAt = makeProjector({...pose, roll: 0, pitch: 0, lift: 0}, heading).at;
    const parts = [];
    const part = (depth, shapes, extra = {}) => parts.push({depth, shapes, ...extra});
    const cap = (a, b, ra, rb) => ({a, b, ra, rb});

    const hip = at(pose.hx, 0, pose.hz), chest = at(pose.cx, 0, pose.cz);

    // Body, with tabby stripes wrapped over the back.
    const bodyDecor = coat.stripe && (cr => {
        cr.setLineWidth(0.05);
        rgb(cr, coat.stripe);
        for (const s of [-0.1, 0.24, 0.58, 0.92]) {
            const x = pose.hx + (pose.cx - pose.hx) * s, z = pose.hz + (pose.cz - pose.hz) * s;
            for (const side of [-1, 1]) {
                const pts = [];
                for (let i = 0; i <= 6; i++) {
                    const b = 0.12 + i * 0.2;
                    const n = dir(0, side * sin(b), cos(b));
                    if (n.d > 0.02)
                        pts.push(at(x, side * sin(b) * 0.22, z + cos(b) * 0.22));
                }
                if (pts.length > 1) {
                    polyline(cr, pts);
                    cr.stroke();
                }
            }
        }
    });
    const bodyShapes = [cap(hip, chest, 0.235, 0.215)];
    if (pose.ball > 0.02) {
        const c = at(0.02, 0, 0.3);
        bodyShapes.push(cap(c, c, 0.33 * pose.ball, 0.33 * pose.ball));
    }
    part((hip.d + chest.d) / 2, bodyShapes, {decor: bodyDecor});

    // Legs.
    const leg = (sx, sy, sz, foot, haunch) => {
        const [fx, fy, fz] = foot;
        // The knee keeps folded and raised legs from looking like sticks.
        const hipJoint = at(sx, sy, sz), paw = at(fx, fy, fz + 0.075);
        const toe = at(fx + 0.07, fy, fz + 0.07);
        const shapes = [cap(hipJoint, paw, haunch, 0.082), cap(paw, toe, 0.082, 0.075)];
        part((hipJoint.d + paw.d) / 2 + 0.02, shapes, {rim: 0.016, joint: cap(hipJoint, hipJoint, haunch + 0.018, haunch + 0.018)});
    };
    leg(pose.cx + 0.02, 0.1, pose.cz - 0.06, [pose.flx, pose.fly, pose.flz], 0.105);
    leg(pose.cx + 0.02, -0.1, pose.cz - 0.06, [pose.frx, pose.fry, pose.frz], 0.105);
    leg(pose.hx - 0.01, 0.1, pose.hz - 0.04, [pose.blx, pose.bly, pose.blz], 0.15);
    leg(pose.hx - 0.01, -0.1, pose.hz - 0.04, [pose.brx, pose.bry, pose.brz], 0.15);

    // Tail: a chain that starts at the rump and never sinks into the floor.
    const tail = [];
    {
        let x = pose.hx - 0.17, y = 0, z = pose.hz + 0.08 - pose.tailDrop, up = pose.tailUp, side = 0;
        const shapes = [];
        let depth = 0;
        const n = 10;
        for (let i = 0; i <= n; i++) {
            tail.push(at(x, y, pose.roll > 1 ? z : max(0.06, z)));
            depth += tail[i].d;
            up += pose.tailCurl;
            side += pose.tailSway;
            x -= 0.088 * cos(up) * cos(side);
            y += 0.088 * cos(up) * sin(side) + 0.03 * sin(side) * abs(sin(up));
            z += 0.088 * sin(up);
        }
        const radius = i => 0.068 - 0.026 * i / n;
        for (let i = 0; i < n; i++)
            shapes.push(cap(tail[i], tail[i + 1], radius(i), radius(i + 1)));
        part(depth / (n + 1), shapes, {
            rim: 0.014,
            decor: coat.stripe && (cr => {
                rgb(cr, coat.stripe);
                for (const i of [3, 5, 7, 9]) {
                    capsule(cr, tail[i], {
                        x: (tail[i].x + tail[i + 1].x) / 2, y: (tail[i].y + tail[i + 1].y) / 2,
                    }, radius(i), radius(i));
                    cr.fill();
                }
            }),
        });
    }

    // Head. h() maps head-local coordinates to body coordinates.
    const [hy, hp, ht] = [pose.headYaw, pose.headPitch, pose.headTilt];
    const spin = (x, y, z) => {
        [y, z] = [y * cos(ht) - z * sin(ht), y * sin(ht) + z * cos(ht)];
        [x, z] = [x * cos(hp) - z * sin(hp), x * sin(hp) + z * cos(hp)];
        return [x * cos(hy) - y * sin(hy), x * sin(hy) + y * cos(hy), z];
    };
    const h = (x, y, z) => {
        const [a, b, c] = spin(x, y, z);
        return at(pose.dx + a, b, pose.dz + c);
    };
    const hn = (x, y, z) => dir(...spin(x, y, z));

    const head = h(0, 0, 0);
    part((head.d + chest.d) / 2 - 0.03, [cap(chest, h(-0.03, 0, -0.06), 0.2, 0.17)]);

    const ears = [-1, 1].map(s => {
        const back = 0.14 * pose.earBack, flat = 0.13 * pose.earBack;
        return {
            pts: [
                h(0.03, s * 0.07, 0.17), h(0.05, s * 0.235, 0.07), h(-0.13, s * 0.17, 0.13),
                h(-0.03 - back, s * (0.215 + back * 0.6), 0.42 - flat),
            ],
            inner: [
                h(0.06, s * 0.12, 0.19), h(0.07, s * 0.205, 0.13),
                h(0.0 - back, s * (0.205 + back * 0.6), 0.35 - flat),
            ],
            facing: hn(1, 0, 0.1).d,
        };
    });
    const muzzle = h(0.185, 0, -0.095);
    part(head.d + 0.04, [
        cap(h(0, -0.075, 0), h(0, 0.075, 0), 0.235, 0.235),
        cap(muzzle, muzzle, 0.12, 0.12),
    ], {
        rim: 0.018, ears,
        decor: cr => paintFace(cr, pose, coat, h, hn),
    });

    parts.sort((a, b) => a.depth - b.depth);
    return {parts, tail, head, top: h(0, 0, 0.3), ground: [floorAt(pose.hx, 0, 0), floorAt(pose.cx, 0, 0)]};
}

function paintFace(cr, pose, coat, h, hn) {
    if (coat.stripe) {
        rgb(cr, coat.stripe);
        cr.setLineWidth(0.045);
        for (const s of [-1, 0, 1]) {
            const pts = [];
            for (let i = 0; i <= 4; i++) {
                const a = 0.75 + i * 0.17; // from forehead to crown
                const y = s * 0.095;
                if (hn(cos(a), s * 0.35, sin(a)).d > 0.05)
                    pts.push(h(cos(a) * 0.235, y, sin(a) * 0.235));
            }
            if (pts.length > 1) {
                polyline(cr, pts);
                cr.stroke();
            }
        }
    }

    const R = 0.243;
    for (const s of [-1, 1]) {
        const az = 0.5, el = 0.07;
        const n = [cos(el) * cos(az), s * cos(el) * sin(az), sin(el)];
        const facing = hn(...n).d;
        if (facing < 0.06)
            continue;
        const c = [n[0] * R, n[1] * R + s * 0.02, n[2] * R];
        const u = [-s * sin(az), cos(az), 0]; // sideways on the face
        const v = [-sin(el) * cos(az), -s * sin(el) * sin(az), cos(el)];
        const p = (a, b) => h(c[0] + u[0] * a + v[0] * b, c[1] + u[1] * a + v[1] * b, c[2] + u[2] * a + v[2] * b);
        const oval = (ru, rv, oa = 0, ob = 0) => {
            const pts = [];
            for (let i = 0; i < 18; i++)
                pts.push(p(oa + ru * cos(i / 18 * TAU), ob + rv * sin(i / 18 * TAU)));
            polyline(cr, pts, true);
        };
        if (pose.dizzy > 0.5) {
            const pts = [];
            for (let i = 0; i <= 22; i++) {
                const a = i / 22 * TAU * 1.8;
                pts.push(p(0.075 * i / 22 * cos(a), 0.075 * i / 22 * sin(a)));
            }
            rgb(cr, coat.line);
            cr.setLineWidth(0.024);
            polyline(cr, pts);
            cr.stroke();
        } else if (pose.happy > 0.5 || pose.eyes < 0.2) {
            // Happy eyes arch up, sleeping eyes sag down.
            const arch = pose.happy > 0.5 ? 0.05 : -0.035;
            const pts = [];
            for (let i = 0; i <= 8; i++) {
                const a = -1 + i / 4;
                pts.push(p(a * 0.066, arch * (1 - a * a) - arch / 2));
            }
            rgb(cr, coat.line);
            cr.setLineWidth(0.032);
            polyline(cr, pts);
            cr.stroke();
        } else {
            rgb(cr, coat.eye);
            oval(0.066, 0.074 * pose.eyes);
            cr.fill();
            rgb(cr, coat.pupil);
            if (coat.stripe)
                oval(0.022, 0.024 * pose.eyes, -0.018, 0.026);
            else
                oval(0.026, 0.058 * pose.eyes);
            cr.fill();
        }
    }

    if (hn(1, 0, 0).d > -0.12) {
        if (pose.mouth > 0.08) {
            const pts = [];
            for (let i = 0; i < 14; i++) {
                const a = i / 14 * TAU;
                pts.push(h(0.275, 0.05 * cos(a), -0.14 - 0.03 * pose.mouth + (0.02 + 0.05 * pose.mouth) * sin(a)));
            }
            rgb(cr, [0.86, 0.32, 0.38]);
            polyline(cr, pts, true);
            cr.fill();
        }
        rgb(cr, coat.nose);
        polyline(cr, [h(0.285, -0.028, -0.045), h(0.285, 0.028, -0.045), h(0.292, 0, -0.08)], true);
        cr.fillPreserve();
        cr.setLineWidth(0.012);
        cr.stroke();
    }
}

// An ear is a small three-sided pyramid, so it keeps its shape in profile.
function earPath(cr, [a, b, c, tip]) {
    for (let [p, q] of [[a, b], [b, c], [c, a]]) {
        // Same winding for every face, otherwise overlaps would cancel out.
        if ((q.x - p.x) * (tip.y - p.y) < (q.y - p.y) * (tip.x - p.x))
            [p, q] = [q, p];
        polyline(cr, [p, q, tip], true);
    }
}

function paintParts(cr, parts, coat, grow, colour) {
    // One flat silhouette in a single colour, enlarged by `grow`.
    rgb(cr, colour);
    for (const part of parts) {
        for (const s of part.shapes) {
            capsule(cr, s.a, s.b, s.ra + grow, s.rb + grow);
            cr.fill();
        }
        for (const ear of part.ears ?? []) {
            earPath(cr, ear.pts);
            cr.fillPreserve();
            cr.setLineWidth(0.05 + 2 * grow);
            cr.stroke();
        }
    }
}

export function paintCat(cr, pose, heading, coatName) {
    const coat = COATS[coatName] ?? COATS.black;
    const cat = buildCat(pose, heading, coat);
    cr.setLineCap(1);
    cr.setLineJoin(1);

    // Soft contact shadow.
    const [g0, g1] = cat.ground;
    const spread = 1 + pose.lift;
    for (let i = 0; i < 5; i++) {
        const r = (0.36 - i * 0.055) * spread;
        cr.save();
        cr.scale(1, SE + 0.05);
        cr.setSourceRGBA(0, 0, 0, 0.045);
        const k = 1 / (SE + 0.05);
        capsule(cr, {x: g0.x + 0.07, y: g0.y * k + 0.02}, {x: g1.x + 0.07, y: g1.y * k + 0.02}, r, r);
        cr.fill();
        cr.restore();
    }

    paintParts(cr, cat.parts, coat, 0.052, coat.outline);
    for (const part of cat.parts) {
        if (part.rim)
            paintParts(cr, [part], coat, part.rim, coat.rim);
        if (part.ears) {
            const behind = part.ears[0].facing > 0;
            const earPass = () => {
                for (const ear of part.ears) {
                    rgb(cr, coat.fur);
                    earPath(cr, ear.pts);
                    cr.fillPreserve();
                    cr.setLineWidth(0.05);
                    cr.stroke();
                    if (behind) {
                        rgb(cr, coat.ear);
                        polyline(cr, ear.inner, true);
                        cr.fill();
                    }
                }
            };
            if (behind)
                earPass();
            paintParts(cr, [{shapes: part.shapes}], coat, 0, coat.fur);
            if (!behind)
                earPass();
        } else {
            // Covering the joint again leaves a rim on the free end only.
            const shapes = part.joint ? [...part.shapes, part.joint] : part.shapes;
            paintParts(cr, [{shapes}], coat, 0, coat.fur);
        }
        if (part.decor)
            part.decor(cr);
    }
    return cat;
}

/* ---------------------------------------------------------------- effects */

const GOLD = [0.93, 0.71, 0.2];
const INK = [0.12, 0.11, 0.14];
const PAPER = [1, 1, 0.985];

function heart(cr, x, y, s, alpha) {
    cr.moveTo(x, y + s * 0.9);
    cr.curveTo(x - s * 1.5, y - s * 0.1, x - s * 0.7, y - s * 1.1, x, y - s * 0.35);
    cr.curveTo(x + s * 0.7, y - s * 1.1, x + s * 1.5, y - s * 0.1, x, y + s * 0.9);
    cr.closePath();
    rgb(cr, PAPER, alpha);
    cr.setLineWidth(0.05);
    cr.strokePreserve();
    rgb(cr, [0.93, 0.36, 0.42], alpha);
    cr.fill();
}

function star(cr, x, y, s, spin) {
    for (let i = 0; i < 10; i++) {
        const r = i % 2 ? s * 0.45 : s, a = spin + i * PI / 5;
        if (i)
            cr.lineTo(x + r * cos(a), y + r * sin(a));
        else
            cr.moveTo(x + r * cos(a), y + r * sin(a));
    }
    cr.closePath();
    rgb(cr, PAPER);
    cr.setLineWidth(0.04);
    cr.strokePreserve();
    rgb(cr, GOLD);
    cr.fill();
}

function letterZ(cr, x, y, s, alpha) {
    for (const [width, colour] of [[0.1, PAPER], [0.045, INK]]) {
        polyline(cr, [{x, y}, {x: x + s, y}, {x, y: y + s}, {x: x + s, y: y + s}]);
        rgb(cr, colour, alpha);
        cr.setLineWidth(width);
        cr.stroke();
    }
}

// name: running animation, t: its age, hot: hotspot in cat space.
export function paintEffects(cr, name, t, cat, hot, ctx) {
    const {head, top} = cat;
    switch (name) {
    case 'leftPaw': case 'rightPaw': case 'bothPaws': {
        const start = {leftPaw: 0.15, rightPaw: 0.06, bothPaws: 0.34}[name];
        const age = name === 'bothPaws' ? t : ctx.age ?? t;
        const k = (age - start) / 0.24;
        if (k <= 0 || k >= 1)
            break;
        const count = name === 'bothPaws' ? 10 : 7;
        for (const [width, colour] of [[0.075, PAPER], [0.036, name === 'rightPaw' ? GOLD : INK]]) {
            rgb(cr, colour, 1 - k * k);
            cr.setLineWidth(width);
            for (let i = 0; i < count; i++) {
                const a = i / count * TAU + 0.3, r0 = 0.13 + 0.14 * k, r1 = r0 + 0.1 * (1 - k);
                cr.moveTo(hot.x + r0 * cos(a), hot.y + r0 * sin(a));
                cr.lineTo(hot.x + r1 * cos(a), hot.y + r1 * sin(a));
            }
            cr.stroke();
        }
        break;
    }
    case 'purr':
        for (let i = 0; i < 4; i++) {
            const k = (t * 0.75 + i * 0.27) % 1;
            if (t * 0.75 + i * 0.27 < 1 && i > 1)
                continue;
            heart(cr, head.x + (i % 2 ? 0.36 : -0.36) + 0.06 * sin(k * 7 + i),
                head.y - 0.12 - 0.5 * k, 0.085 * smooth(k * 5), 1 - smooth((k - 0.6) / 0.4));
        }
        for (const side of [-1, 1]) {
            for (let i = 0; i < 2; i++) {
                const wob = 0.015 * sin(t * 50), r = 0.5 + i * 0.09 + wob, mid = side > 0 ? 0 : PI;
                rgb(cr, [0.5, 0.5, 0.53], 0.75);
                cr.setLineWidth(0.028);
                cr.newSubPath();
                cr.arc(0, -0.38, r + 0.12, mid - 0.24, mid + 0.24);
                cr.stroke();
            }
        }
        break;
    case 'fall':
        if (t > 1.35 && t < 3.15) {
            for (let i = 0; i < 4; i++) {
                const a = t * 4.2 + i * TAU / 4;
                star(cr, head.x + 0.34 * cos(a), head.y - 0.4 + 0.11 * sin(a), 0.075, t * 2 + i);
            }
        }
        break;
    case 'sleep':
        for (let i = 0; i < 2; i++) {
            const k = (t * 0.38 + i * 0.5) % 1;
            if (t * 0.38 + i * 0.5 < 0.5)
                continue;
            letterZ(cr, head.x + 0.2 + 0.18 * k, head.y - 0.45 - 0.5 * k,
                0.09 + 0.09 * k, bump(k, 0, 0.2, 0.65, 1));
        }
        break;
    case 'loading':
        for (const [grow, colour] of [[0.022, PAPER], [0, GOLD]]) {
            for (let i = 0; i < 8; i++) {
                const a = i / 8 * TAU, age = (floor(t * 11) - i + 800) % 8;
                rgb(cr, grow ? colour : mixColour(GOLD, [0.86, 0.85, 0.82], age / 7));
                cr.newSubPath();
                cr.arc(top.x + 0.13 * cos(a), top.y - 0.3 + 0.13 * sin(a), 0.032 + grow, 0, TAU);
                cr.fill();
            }
        }
        break;
    case 'meow': {
        const s = (0.62 + 0.55 * (ctx.volume ?? 0.5)) * smooth(t / 0.12);
        if (s < 0.05)
            break;
        cr.save();
        cr.translate(head.x, head.y - 0.5);
        cr.scale(s, s);
        for (const [x, y, r] of [[0.02, 0.07, 0.035], [0.0, -0.03, 0.055]]) {
            cr.newSubPath();
            cr.arc(x, y, r, 0, TAU);
            rgb(cr, PAPER);
            cr.fillPreserve();
            rgb(cr, INK);
            cr.setLineWidth(0.025);
            cr.stroke();
        }
        cr.selectFontFace('sans-serif', 0, 1);
        cr.setFontSize(0.25);
        const word = ctx.meow ?? 'MEOW!';
        const half = cr.textExtents(word).width / 2;
        cr.save();
        cr.translate(0, -0.3);
        cr.scale(half + 0.14, 0.2);
        cr.newSubPath();
        cr.arc(0, 0, 1, 0, TAU);
        cr.restore();
        rgb(cr, PAPER);
        cr.fillPreserve();
        rgb(cr, INK);
        cr.setLineWidth(0.035);
        cr.stroke();
        cr.rotate(-0.04);
        cr.moveTo(-half - 0.01, -0.21);
        cr.showText(word);
        cr.restore();
        break;
    }
    }
}

const mixColour = (a, b, k) => a.map((v, i) => v + (b[i] - v) * k);

// A small ring that marks the exact click position.
export const HOTSPOT_RADIUS = 0.062;

export function paintHotspot(cr) {
    for (const [r, colour] of [[HOTSPOT_RADIUS, PAPER], [0.04, INK], [0.02, GOLD]]) {
        rgb(cr, colour);
        cr.newSubPath();
        cr.arc(0, 0, r, 0, TAU);
        cr.fill();
    }
}

// Paints one complete frame. The context's origin is the front of the cat (see
// hotspotOffset) and one unit is `unit` pixels.
export function paintFrame(cr, unit, frame) {
    const {pose, heading, coat, name, t, ctx} = frame;
    const off = hotspotOffset(heading);
    cr.save();
    cr.scale(unit, unit);
    cr.save();
    cr.translate(-off.x, -off.y);
    const cat = paintCat(cr, pose, heading, coat);
    paintEffects(cr, name, t, cat, off, ctx ?? {});
    if (ctx?.loading && name !== 'loading')
        paintEffects(cr, 'loading', ctx.clock ?? t, cat, off, ctx);
    cr.restore();
    cr.restore();
}

export const easing = {smooth, blend: (dt, rate) => 1 - exp(-dt * rate)};
