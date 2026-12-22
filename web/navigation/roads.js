// The roads of the far view. A late map holds tens of thousands of road tiles
// that hardly ever change, so they are painted once, somewhat wider than the
// screen, and the picture moves with the camera.
const MARGIN = 256, COLOUR = '#d6b57b';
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

function inside({ a, b, c, d, e, f }, [x0, y0, x1, y1], width, height) {
  const xs = [x0 * a + y0 * c, x1 * a + y0 * c, x0 * a + y1 * c, x1 * a + y1 * c].map(x => x + e);
  const ys = [x0 * b + y0 * d, x1 * b + y0 * d, x0 * b + y1 * d, x1 * b + y1 * d].map(y => y + f);
  return Math.max(...xs) >= 0 && Math.min(...xs) <= width && Math.max(...ys) >= 0 && Math.min(...ys) <= height;
}

export function createRoads() {
  let owners = [], picture = null, style = '', painted = null;
  function paint(context, matrix) {
    const { width, height } = context.canvas;
    owners.forEach((parts, own) => {
      // One fill for all: blocks filled apart would show a seam between them.
      const path = new Path2D();
      let shown = 0;
      for (const part of parts) if (inside(matrix, part.box, width, height)) { path.addPath(part.path); shown++; }
      if (!shown) return;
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
    set(rects) { owners = rects.map(blocks); painted = null; if (picture && !rects.some(list => list.length)) picture.width = picture.height = 0; },
    draw(context, matrix) {
      if (!owners.some(parts => parts.length)) return;
      const { width, height } = context.canvas, { a, b, c, d, e, f } = matrix;
      const next = [a, b, c, d, width, height].join();
      // The zoom still moves: a picture would not outlive this frame.
      if (next !== style) { style = next; painted = null; paint(context, matrix); return; }
      if (!painted || Math.abs(e - painted.e) > MARGIN || Math.abs(f - painted.f) > MARGIN) {
        picture ??= document.createElement('canvas');
        // Setting the size also clears it.
        picture.width = width + 2 * MARGIN; picture.height = height + 2 * MARGIN;
        paint(picture.getContext('2d'), new DOMMatrix([a, b, c, d, e + MARGIN, f + MARGIN]));
        painted = { e, f };
      }
      const x = MARGIN - Math.round(e - painted.e), y = MARGIN - Math.round(f - painted.f);
      context.save();
      context.resetTransform();
      context.drawImage(picture, x, y, width, height, 0, 0, width, height);
      context.restore();
    },
  };
}
