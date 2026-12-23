// The board of the far view: every layer hands its items to the one grouping
// rule (group.js), and all groups are placed together without overlap
// (arrange.js). A layer is { name, lane, source, version, box }, listed most
// important first.
import { arrange } from '/navigation/landscape/layout/arrange.js';

// Further than this from its ground, a symbol is tied to it by a line.
export const TETHER = 34;

export function initBoard() {
  let held = '', symbols = [], yielded = false;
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
        held = key;
        symbols = layers.flatMap(({ name, box }, at) => [...groups[at]].sort((a, b) => b.weight - a.weight || a.x - b.x || a.y - b.y)
          .map(group => ({ layer: name, group, x: group.x, y: group.y, box: box(group) })));
      }
      if (!same || blocks.length || yielded) {
        yielded = blocks.length > 0;
        arrange(symbols, unit, blocks.map(([x0, y0, x1, y1]) => [x0 + ox, y0 + oy, x1 + ox, y1 + oy]),
          blocks.length ? [ox, oy, ox + width, oy + height] : null, same && yielded);
      }
      const seen = [];
      for (const { layer, group, box, px, py, ax, ay } of symbols) {
        const x = px - ox, y = py - oy;
        if (x + box.half < 0 || x - box.half > width || y + box.below < 0 || y - box.above > height) continue;
        seen.push({ layer, group, box, x, y, gx: ax - ox, gy: ay - oy, unit });
      }
      return seen;
    },
    reset() { held = ''; symbols = []; },
  };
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
