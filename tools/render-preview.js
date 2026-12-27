// Renders the animations as numbered PNG frames, without GNOME Shell.
// Usage: gjs -m tools/render-preview.js OUTPUT_DIR
import Cairo from 'cairo';
import {ANIMATIONS, DURATION, paintFrame} from '../catcursor@michaelkleinhenz.github.io/cat.js';

const [dir] = ARGV;
const CELL = 150, UNIT = 50, FPS = 20, SECONDS = 3.6, LABEL = 24;
const LEFT = Math.PI * 0.75;
const CELLS = [
    ['walk', 'Move'], ['run', 'Move fast'], ['leftPaw', 'Left click'],
    ['rightPaw', 'Right click'], ['bothPaws', 'Middle click'], ['drag', 'Drag'],
    ['roll', 'Scroll'], ['meow', 'Volume'], ['loading', 'App starting'],
    ['purr', 'Shake gently'], ['fall', 'Shake hard'], ['sleep', 'Rest'],
];
const COLUMNS = 6, ROWS = 4;
const width = COLUMNS * CELL, height = ROWS * (CELL + LABEL);

for (let f = 0; f < FPS * SECONDS; f++) {
    const now = f / FPS;
    const surface = new Cairo.ImageSurface(Cairo.Format.ARGB32, width, height);
    const cr = new Cairo.Context(surface);
    cr.setSourceRGB(0.92, 0.92, 0.91);
    cr.paint();
    ['black', 'orange'].forEach((coat, block) => CELLS.forEach(([name, label], i) => {
        const x = (i % COLUMNS) * CELL;
        const y = (block * 2 + Math.floor(i / COLUMNS)) * (CELL + LABEL);
        const t = name === 'sleep' ? now + 3 : DURATION[name] ? now % Math.max(1.2, DURATION[name]) : now;
        const ctx = {
            phase: now * 2 * Math.PI * (name === 'run' ? 2.5 : 5 / 3), roll: now * 2 * Math.PI * 5 / 3,
            clock: now, volume: 0.5 + 0.4 * Math.sin(now * 3.5), heading: LEFT,
        };
        cr.save();
        cr.rectangle(x, y, CELL, CELL);
        cr.clip();
        cr.translate(x + CELL * 0.3, y + CELL * 0.86);
        paintFrame(cr, UNIT, {
            pose: ANIMATIONS[name](DURATION[name] ? Math.min(t, DURATION[name]) : t, ctx),
            heading: LEFT, coat, name, t, ctx, dot: false,
        });
        cr.restore();
        cr.setSourceRGB(0.25, 0.25, 0.27);
        cr.selectFontFace('sans-serif', 0, 0);
        cr.setFontSize(13);
        cr.moveTo(x + (CELL - cr.textExtents(label).width) / 2, y + CELL + 12);
        cr.showText(label);
    }));
    surface.writeToPNG(`${dir}/${String(f).padStart(3, '0')}.png`);
    cr.$dispose();
}
