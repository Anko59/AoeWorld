// The lines between provinces, twenty thousand on a big map. They are kept in
// blocks of the map, and blocks off the screen are left out.
import { touches } from '/navigation/landscape/layout/picture.js';

const BLOCK = 64;

export function borderBlocks(borders) {
  const blocks = new Map();
  for (const [x0, y0, x1, y1] of borders) {
    const at = `${Math.floor(x0 / BLOCK)},${Math.floor(y0 / BLOCK)}`;
    let block = blocks.get(at);
    if (!block) blocks.set(at, block = { path: new Path2D(), box: [Infinity, Infinity, -Infinity, -Infinity] });
    const { path, box } = block;
    path.moveTo(x0, y0);
    path.lineTo(x1, y1);
    box[0] = Math.min(box[0], x0, x1);
    box[1] = Math.min(box[1], y0, y1);
    box[2] = Math.max(box[2], x0, x1);
    box[3] = Math.max(box[3], y0, y1);
  }
  return [...blocks.values()];
}

// `matrix` places the sample grid. The lines are placed before they are
// stroked, so they are as wide in every direction.
export function paintBorders(context, matrix, blocks, scale) {
  const lines = new Path2D();
  for (const { path, box } of blocks) if (touches(matrix, box, context.canvas, 2 / scale)) lines.addPath(path, matrix);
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
