// The lines between provinces. The package gives them as steps of one cell,
// tens of thousands on a big map: steps in a row become one line, and blocks of
// the map that are off the screen are left out.
import { touches } from '/navigation/landscape/layout/picture.js';

const BLOCK = 64;

export function borderBlocks(borders) {
  const blocks = new Map();
  for (const [x, y, nx, ny] of borders) {
    const line = [Math.min(x, nx), Math.min(y, ny), Math.max(x, nx), Math.max(y, ny)];
    const at = `${Math.floor(line[0] / BLOCK)},${Math.floor(line[1] / BLOCK)}`;
    const list = blocks.get(at); if (list) list.push(line); else blocks.set(at, [line]);
  }
  return [...blocks.values()].map(list => {
    const across = list.filter(line => line[1] === line[3]).sort((p, q) => p[1] - q[1] || p[0] - q[0]);
    const down = list.filter(line => line[1] !== line[3]).sort((p, q) => p[0] - q[0] || p[1] - q[1]);
    const lines = [];
    for (const line of across) {
      const last = lines.at(-1);
      if (last && last[1] === line[1] && last[2] === line[0]) last[2] = line[2]; else lines.push(line);
    }
    const flat = lines.length;
    for (const line of down) {
      const last = lines.length > flat ? lines.at(-1) : null;
      if (last && last[0] === last[2] && last[0] === line[0] && line[0] === line[2] && last[3] === line[1]) last[3] = line[3]; else lines.push(line);
    }
    const path = new Path2D(), box = [Infinity, Infinity, -Infinity, -Infinity];
    for (const [x0, y0, x1, y1] of lines) {
      path.moveTo(x0, y0); path.lineTo(x1, y1);
      box[0] = Math.min(box[0], x0); box[1] = Math.min(box[1], y0); box[2] = Math.max(box[2], x1); box[3] = Math.max(box[3], y1);
    }
    return { path, box };
  });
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
