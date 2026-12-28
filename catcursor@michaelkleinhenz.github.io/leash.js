// Keeps the cat at a fixed distance from the pointer, like something towed on a
// rigid rope: it trails behind and never jumps when the pointer turns.

const {PI, atan2, abs, cos, hypot, min, sign, sin} = Math;
const STEP = PI / 12;

export class Leash {
    constructor() {
        this.x = 0;
        this.y = 0;
        this._angle = PI / 4; // from the pointer to the cat: down and to the right
        this._started = false;
    }

    // Tows the cat along after the pointer has moved.
    follow(pointer, length) {
        const dx = this.x - pointer.x, dy = this.y - pointer.y;
        if (this._started && hypot(dx, dy) > 0.5)
            this._angle = atan2(dy, dx);
        this._started = true;
        [this.x, this.y] = this._at(pointer, length, this._angle);
    }

    // Walks around the pointer if the cat is outside `bounds`. Returns the
    // direction it walks in, or null if it can stay where it is.
    stayInside(pointer, length, bounds, maxTurn) {
        const inside = angle => {
            const [x, y] = this._at(pointer, length, angle);
            return x >= bounds.left && x <= bounds.right && y >= bounds.top && y <= bounds.bottom;
        };
        if (inside(this._angle))
            return null;
        for (let turn = STEP; turn <= PI + 1e-6; turn += STEP) {
            const way = [turn, -turn].find(t => inside(this._angle + t));
            if (way) {
                this._angle += sign(way) * min(abs(way), maxTurn);
                [this.x, this.y] = this._at(pointer, length, this._angle);
                return this._angle + sign(way) * PI / 2;
            }
        }
        return null;
    }

    _at(pointer, length, angle) {
        return [pointer.x + cos(angle) * length, pointer.y + sin(angle) * length];
    }
}
