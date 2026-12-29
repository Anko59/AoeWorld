// The same centre lines as the close view. Cache one path per block and
// ownership class. Panning reuses the picture and never searches for joins.
import { createPicture, touches } from '/navigation/landscape/layout/picture.js';

const COLOUR = '#d6b57b';
const BLOCK = 256;
const group = (x, y) => Math.floor(x / BLOCK) + Math.floor(y / BLOCK) * 65536;
// Up to 262144 tiles per axis plus a halo for neighbour probes.
// JavaScript numbers hold the full key exactly. Bitwise shifts truncate it.
const STRIDE = 524288;
const key = (x, y) => x + y * STRIDE;
const axes = [[1, 0], [0, 1], [1, 1], [1, -1]];

function sorted(values, tiles, own) {
  const found = new Map();
  for (let at = 0; at + 4 <= values.length; at += 4) {
    const x = values[at], y = values[at + 1], id = group(x, y);
    let row = found.get(id); if (!row) found.set(id, row = []);
    row.push(x, y);
    tiles.set(key(x, y), own);
  }
  return found;
}

function block(id, row, own, tiles) {
  const path = new Path2D(), box = [Infinity, Infinity, -Infinity, -Infinity];
  const has = (x, y) => tiles.has(key(x, y));
  // A diagonal can only span an empty corner. Never shortcut a bend.
  const link = (x, y, dx, dy) => has(x + dx, y + dy) &&
    (!dx || !dy || (!has(x + dx, y) && !has(x, y + dy)));
  const here = (x, y) => group(x, y) === id && tiles.get(key(x, y)) === own;
  for (let at = 0; at < row.length; at += 2) {
    const x = row[at], y = row[at + 1];
    box[0] = Math.min(box[0], x - 1); box[1] = Math.min(box[1], y - 1);
    box[2] = Math.max(box[2], x + 2); box[3] = Math.max(box[3], y + 2);
    let linked = false;
    for (const [dx, dy] of axes) {
      const back = link(x, y, -dx, -dy), ahead = link(x, y, dx, dy);
      if (!back && !ahead) continue;
      linked = true;
      if (back && here(x - dx, y - dy)) continue;
      // Coalesce straight runs. Adjacent blocks meet at the midpoint.
      let end = 0;
      while (link(x + end * dx, y + end * dy, dx, dy)) {
        if (!here(x + (end + 1) * dx, y + (end + 1) * dy)) { end += .5; break; }
        end++;
      }
      path.moveTo(x + .5 - (back ? dx / 2 : 0), y + .5 - (back ? dy / 2 : 0));
      path.lineTo(x + .5 + end * dx, y + .5 + end * dy);
    }
    if (!linked) { path.moveTo(x + .5, y + .5); path.lineTo(x + .5, y + .5); }
  }
  return { path, box };
}


export function createRoads() {
  const picture = createPicture();
  const owners = [new Map(), new Map()];
  let previous = new Map();
  function set(rows) {
    const tiles = new Map(), changed = new Map(), dirty = new Set();
    const groups = rows.map((values, own) => sorted(values, tiles, own));
    // A changed endpoint can also change the last join in an adjoining
    // block, even if it belongs to a different realm.
    function spoil(from, to) {
      for (const [at, own] of from) {
        if (to.get(at) === own) continue;
        const y = Math.floor(at / STRIDE), x = at % STRIDE;
        // Rebuild paths by block, but only repaint the changed joins.
        const id = group(x, y), box = changed.get(id) ?? [x, y, x, y];
        box[0] = Math.min(box[0], x - 1); box[1] = Math.min(box[1], y - 1);
        box[2] = Math.max(box[2], x + 2); box[3] = Math.max(box[3], y + 2);
        changed.set(id, box);
        for (const dy of [-1, 1]) for (const dx of [-1, 1]) dirty.add(group(x + dx, y + dy));
      }
    }
    spoil(tiles, previous);
    spoil(previous, tiles);
    previous = tiles;
    owners.forEach((held, own) => {
      for (const id of dirty) {
        const row = groups[own].get(id);
        if (!row) { held.delete(id); continue; }
        held.set(id, block(id, row, own, tiles));
      }
    });
    if (tiles.size) picture.spoil(changed.values()); else picture.clear();
  }
  function paint(context, matrix, part) {
    owners.forEach((parts, own) => {
      const path = new Path2D(), shown = [...parts.values()].filter(({ box }) => touches(matrix, box, context.canvas, 1, part));
      if (!shown.length) return;
      for (const part of shown) path.addPath(part.path);
      context.save();
      context.setTransform(matrix);
      context.globalAlpha = own ? .25 : 1;
      context.strokeStyle = COLOUR;
      context.lineCap = 'round';
      context.lineWidth = .61;
      context.stroke(path);
      context.restore();
    });
  }
  return {
    set,
    release: picture.clear,
    draw(context, matrix) { if (owners.some(parts => parts.size)) picture.draw(context, matrix, 0, paint); },
  };
}
