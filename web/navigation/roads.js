// The roads of the far view. A late map holds tens of thousands of road tiles
// that hardly ever change.
import { createPicture, touches } from '/navigation/landscape/layout/picture.js';

const COLOUR = '#d6b57b';
// Tiles per side of the blocks that are left out when they are off the screen.
const BLOCK = 256;

// Joins tiles that touch along a row into one rectangle: the same area.
function joined(rects) {
  rects.sort((p, q) => p[1] - q[1] || p[3] - q[3] || p[0] - q[0]);
  const runs = [];
  for (const [x0, y0, x1, y1] of rects) {
    const last = runs.at(-1);
    if (last && last[1] === y0 && last[3] === y1 && x0 <= last[2]) last[2] = Math.max(last[2], x1);
    else runs.push([x0, y0, x1, y1]);
  }
  return runs;
}

function blocks(rects) {
  const found = new Map();
  for (const rect of rects) {
    const at = `${Math.floor(rect[0] / BLOCK)},${Math.floor(rect[1] / BLOCK)}`;
    const list = found.get(at); if (list) list.push(rect); else found.set(at, [rect]);
  }
  return [...found.values()].map(list => {
    const path = new Path2D(), box = [Infinity, Infinity, -Infinity, -Infinity];
    for (const [x0, y0, x1, y1] of joined(list)) {
      path.rect(x0, y0, x1 - x0, y1 - y0);
      box[0] = Math.min(box[0], x0); box[1] = Math.min(box[1], y0); box[2] = Math.max(box[2], x1); box[3] = Math.max(box[3], y1);
    }
    return { path, box };
  });
}

export function createRoads() {
  const picture = createPicture();
  let owners = [], revision = 0;
  function paint(context, matrix) {
    owners.forEach((parts, own) => {
      // One fill for all: blocks filled apart would show a seam between them.
      const path = new Path2D(), shown = parts.filter(({ box }) => touches(matrix, box, context.canvas));
      if (!shown.length) return;
      for (const part of shown) path.addPath(part.path);
      context.save();
      context.setTransform(matrix);
      context.globalAlpha = own ? .25 : 1;
      context.fillStyle = COLOUR;
      context.fill(path);
      context.restore();
    });
  }
  return {
    // Rectangles [x0, y0, x1, y1] in tiles: another realm's, then your own.
    set(rects) { owners = rects.map(blocks); revision++; if (!rects.some(list => list.length)) picture.clear(); },
    release: picture.clear,
    draw(context, matrix) { if (owners.some(parts => parts.length)) picture.draw(context, matrix, revision, paint); },
  };
}
