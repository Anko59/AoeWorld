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

// The road tiles by block, as flat rows of x0, y0, x1, y1.
function sorted(values) {
  const found = new Map();
  for (let at = 0; at + 4 <= values.length; at += 4) {
    const key = `${Math.floor(values[at] / BLOCK)},${Math.floor(values[at + 1] / BLOCK)}`;
    let row = found.get(key); if (!row) found.set(key, row = []);
    row.push(values[at], values[at + 1], values[at + 2], values[at + 3]);
  }
  return found;
}

function block(row) {
  const path = new Path2D(), box = [Infinity, Infinity, -Infinity, -Infinity], rects = [];
  for (let at = 0; at < row.length; at += 4) rects.push(row.slice(at, at + 4));
  for (const [x0, y0, x1, y1] of joined(rects)) {
    path.rect(x0, y0, x1 - x0, y1 - y0);
    box[0] = Math.min(box[0], x0); box[1] = Math.min(box[1], y0); box[2] = Math.max(box[2], x1); box[3] = Math.max(box[3], y1);
  }
  return { row, path, box };
}

const same = (a, b) => a.length === b.length && a.every((value, at) => value === b[at]);

export function createRoads() {
  const picture = createPicture();
  let owners = [new Map(), new Map()];
  // Builds anew only the blocks whose roads changed: in a late game some road
  // of the map is laid or lost every second or so.
  function change(held, values) {
    const next = new Map(), changed = [];
    for (const [key, row] of sorted(values)) {
      const old = held.get(key);
      if (old && same(old.row, row)) { next.set(key, old); continue; }
      const made = block(row);
      next.set(key, made); changed.push(made.box); if (old) changed.push(old.box);
    }
    for (const [key, old] of held) if (!next.has(key)) changed.push(old.box);
    picture.spoil(changed);
    return next;
  }
  function paint(context, matrix, part) {
    owners.forEach((parts, own) => {
      // One fill for all: blocks filled apart would show a seam between them.
      const path = new Path2D(), shown = [...parts.values()].filter(({ box }) => touches(matrix, box, context.canvas, 1, part));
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
    // Flat rows of x0, y0, x1, y1 in tiles: another realm's, then your own.
    set(rows) { owners = owners.map((held, own) => change(held, rows[own])); if (!owners.some(parts => parts.size)) picture.clear(); },
    release: picture.clear,
    draw(context, matrix) { if (owners.some(parts => parts.size)) picture.draw(context, matrix, 0, paint); },
  };
}
