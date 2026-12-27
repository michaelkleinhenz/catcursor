// Recognises shaking from pointer movement.

const WINDOW = 750;          // ms
const MIN_SWING = 18;        // px between two turning points
const HARD_SPEED = 1700;     // px/s

export class ShakeDetector {
    constructor() {
        this.reset();
        this._quietUntil = 0;
    }

    reset() {
        this._axes = [0, 1].map(() => ({sign: 0, travel: 0, since: 0, turns: []}));
        this._started = 0;
    }

    // Returns 'hard', 'gentle' or null.
    feed(now, dx, dy) {
        if (now < this._quietUntil)
            return null;
        let result = null;
        [dx, dy].forEach((d, i) => {
            const axis = this._axes[i];
            if (d !== 0) {
                const sign = Math.sign(d);
                if (sign !== axis.sign) {
                    if (axis.travel >= MIN_SWING)
                        axis.turns.push({time: now, travel: axis.travel, took: Math.max(8, now - axis.since)});
                    axis.sign = sign;
                    axis.travel = 0;
                    axis.since = now;
                }
                axis.travel += Math.abs(d);
            }
            axis.turns = axis.turns.filter(t => now - t.time < WINDOW);
        });

        const {turns} = this._axes.reduce((a, b) => b.turns.length > a.turns.length ? b : a);
        if (turns.length < 4) {
            this._started = 0;
            return null;
        }
        this._started ||= now;
        const speed = 1000 * turns.reduce((sum, t) => sum + t.travel, 0) /
            turns.reduce((sum, t) => sum + t.took, 0);
        if (turns.length >= 5 && speed > HARD_SPEED)
            result = 'hard';
        else if (now - this._started > 450)
            result = 'gentle';
        if (result) {
            this.reset();
            this._quietUntil = now + 1500;
        }
        return result;
    }
}
