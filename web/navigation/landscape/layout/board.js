// The board of the far view: every layer hands its items to the one grouping
// rule (group.js), and all groups are placed together without overlap
// (arrange.js). A layer is { name, lane, source, version, box }, listed most
// important first.
import { arrange } from '/navigation/landscape/layout/arrange.js';

// Further than this from its ground, a symbol is tied to it by a line.
export const TETHER = 34;

export function initBoard() {
  let held = '', data = '', symbols = [], yielded = false;
  return {
    // view: { cx, cy (tiles), unit (CSS px per tile across), width, height (CSS px) }.
    // `blocks` are screen rectangles that are already drawn: [x0, y0, x1, y1].
    // Returns the symbols that touch the view: { layer, group, box, x, y (drawn), gx, gy (ground), unit }.
    layout(layers, view, blocks = []) {
      const { cx, cy, unit, width, height } = view;
      const ox = (cx - cy) * unit - width / 2, oy = (cx + cy) * unit / 2 - height / 2;
      const groups = layers.map(({ lane, source, version }) => lane.groups(source, version, view));
      const key = [unit, ...layers.map(({ name, lane }) => name + lane.revision)].join();
      // The plane moves with the camera: panning alone leaves every symbol in its
      // place, except one that a building or the edge of the view now takes.
      const same = key === held;
      if (!same) {
        const known = [unit, ...layers.map(({ version }) => version)].join('|');
        const before = known === data ? symbols : [];
        held = key; data = known;
        symbols = layers.flatMap(({ name, box }, at) => [...groups[at]].sort((a, b) => b.weight - a.weight || a.x - b.x || a.y - b.y)
          .map(group => ({ layer: name, group, x: group.x, y: group.y, box: box(group) })));
        settle(symbols, before);
      }
      if (!same || blocks.length || yielded) {
        // Without the buildings they made way for, symbols return to their ground.
        const keep = blocks.length > 0 || !yielded;
        yielded = blocks.length > 0;
        arrange(symbols, unit, blocks.map(([x0, y0, x1, y1]) => [x0 + ox, y0 + oy, x1 + ox, y1 + oy]),
          blocks.length ? [ox, oy, ox + width, oy + height] : null, keep);
      }
      const seen = [];
      for (const { layer, group, box, px, py, ax, ay } of symbols) {
        const x = px - ox, y = py - oy;
        if (x + box.half < 0 || x - box.half > width || y + box.below < 0 || y - box.above > height) continue;
        seen.push({ layer, group, box, x, y, gx: ax - ox, gy: ay - oy, unit });
      }
      return seen;
    },
    reset() { held = ''; data = ''; symbols = []; yielded = false; },
  };
}

// New groups are made whenever the camera enters another block of the plane. One
// that stands for the same as before on the same ground keeps its place.
function settle(symbols, before) {
  const name = ({ layer, group, x, y }) => [layer, group.side, x, y].join();
  const known = new Map(before.map(symbol => [name(symbol), symbol]));
  for (const symbol of symbols) {
    const old = known.get(name(symbol));
    if (!old || old.box.half !== symbol.box.half || old.box.above !== symbol.box.above || old.box.below !== symbol.box.below) continue;
    const { px, py, ax, ay, crowded, outside } = old;
    Object.assign(symbol, { px, py, ax, ay, crowded, outside });
  }
}

// Lines from moved symbols to the ground they stand for, under all symbols.
export function drawTethers(context, symbols) {
  context.beginPath();
  for (const { x, y, gx, gy } of symbols) {
    if (Math.hypot(x - gx, y - gy) <= TETHER) continue;
    context.moveTo(x, y); context.lineTo(gx, gy);
    context.moveTo(gx + 2.5, gy); context.arc(gx, gy, 2.5, 0, Math.PI * 2);
  }
  context.lineWidth = 3; context.strokeStyle = 'rgba(20,12,6,.55)'; context.stroke();
  context.lineWidth = 1.3; context.strokeStyle = 'rgba(255,240,200,.85)'; context.stroke();
}
