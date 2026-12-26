// The lines between provinces, twenty thousand on a big map. They are kept in
// blocks of the map, and blocks off the screen are left out. Only the pieces on
// explored ground are drawn: the outline of a coast is knowledge too.
import { touches } from '/navigation/landscape/layout/picture.js';

const BLOCK = 64;

export function borderBlocks(borders) {
  const blocks = new Map();
  for (const [x0, y0, x1, y1] of borders) {
    const dx = Math.sign(x1 - x0), dy = Math.sign(y1 - y0);
    // Each line in pieces of one sample, which are explored one by one.
    for (let left = Math.max(Math.abs(x1 - x0), Math.abs(y1 - y0)), x = x0, y = y0; left > 0; left--, x += dx, y += dy) {
      const at = `${Math.floor(x / BLOCK)},${Math.floor(y / BLOCK)}`;
      let block = blocks.get(at);
      if (!block) blocks.set(at, block = { pieces: [], known: '', shown: 0, path: new Path2D(), box: [Infinity, Infinity, -Infinity, -Infinity] });
      const { pieces, box } = block;
      pieces.push([x, y, x + dx, y + dy]);
      box[0] = Math.min(box[0], x);
      box[1] = Math.min(box[1], y);
      box[2] = Math.max(box[2], x + dx);
      box[3] = Math.max(box[3], y + dy);
    }
  }
  return [...blocks.values()];
}

// Keeps the pieces whose middle is `explored(x, y)` and returns the boxes of
// the blocks where that changed something.
export function exploreBorders(blocks, explored) {
  const changed = [];
  for (const block of blocks) {
    const shown = block.pieces.filter(([x0, y0, x1, y1]) => explored((x0 + x1) / 2, (y0 + y1) / 2));
    const known = shown.length === block.pieces.length ? 'all' : shown.join(';');
    if (known === block.known) continue;
    block.known = known;
    block.shown = shown.length;
    block.path = new Path2D();
    let x = NaN, y = NaN;
    for (const [x0, y0, x1, y1] of shown) {
      if (x0 !== x || y0 !== y) block.path.moveTo(x0, y0);
      block.path.lineTo(x = x1, y = y1);
    }
    changed.push(block.box);
  }
  return changed;
}

// `matrix` places the sample grid. The lines are placed before they are
// stroked, so they are as wide in every direction.
export function paintBorders(context, matrix, blocks, scale, part) {
  const lines = new Path2D();
  for (const { path, box, shown } of blocks) if (shown && touches(matrix, box, context.canvas, 2 / scale, part)) lines.addPath(path, matrix);
  context.save();
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.lineJoin = 'round';
  context.lineCap = 'round';
  context.strokeStyle = '#21160ee6';
  context.lineWidth = 2.8 / scale;
  context.stroke(lines);
  context.strokeStyle = '#d9ac67e6';
  context.lineWidth = 1.15 / scale;
  context.stroke(lines);
  context.restore();
}
