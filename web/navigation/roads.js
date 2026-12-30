// The same centre lines as the close view. Keep the two local coordinates
// of a tile in one word. Build paths only for blocks the picture needs.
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
    row.push(x % BLOCK + (y % BLOCK) * BLOCK);
    tiles.set(key(x, y), own);
  }
  return found;
}

function block(id, row) {
  const x = (id % 65536) * BLOCK, y = Math.floor(id / 65536) * BLOCK;
  return { id, x, y, row: Uint16Array.from(row), paths: null,
    box: [x - 1, y - 1, x + BLOCK + 1, y + BLOCK + 1] };
}

function trace({ id, row, x: left, y: top }, own, tiles) {
  const side = new Path2D(), main = new Path2D();
  let dots = null;
  const bank = (x, y) => tiles.get(key(x, y)) === 2;
  const has = (x, y) => tiles.has(key(x, y));
  // A diagonal can only span an empty corner. Never shortcut a bend.
  const link = (x, y, dx, dy) => has(x + dx, y + dy) &&
    (!dx || !dy || (!has(x + dx, y) && !has(x, y + dy)));
  const here = (x, y) => group(x, y) === id && tiles.get(key(x, y)) === own;
  for (const tile of row) {
    const x = left + tile % BLOCK, y = top + Math.floor(tile / BLOCK);
    let linked = false;
    for (const [dx, dy] of axes) {
      const back = link(x, y, -dx, -dy), ahead = link(x, y, dx, dy);
      if (!back && !ahead) continue;
      linked = true;
      if (back && here(x - dx, y - dy)) continue;
      // Coalesce straight runs. Adjacent blocks meet at the midpoint.
      let end = 0;
      while (link(x + end * dx, y + end * dy, dx, dy)) {
        if (!here(x + (end + 1) * dx, y + (end + 1) * dy)) { end += bank(x + (end + 1) * dx, y + (end + 1) * dy) ? 1 : .5; break; }
        end++;
      }
      // A run of six or more tiles reads as a main road. Include
      // neighbours beyond the block, for the same width on both sides.
      let first = 0, last = Math.floor(end);
      while (last - first < 5 && link(x + first * dx, y + first * dy, -dx, -dy)) first--;
      while (last - first < 5 && link(x + last * dx, y + last * dy, dx, dy)) last++;
      const path = last - first >= 5 ? main : side;
      const start = !back ? 0 : bank(x - dx, y - dy) ? 1 : .5;
      path.moveTo(x + .5 - start * dx, y + .5 - start * dy);
      path.lineTo(x + .5 + end * dx, y + .5 + end * dy);
    }
    // A zero-length stroke can disappear when paths are combined.
    // Paint the round cap of an isolated side road explicitly.
    if (!linked) {
      dots ??= new Path2D();
      dots.moveTo(x + .5 + .55 / 2, y + .5);
      dots.arc(x + .5, y + .5, .55 / 2, 0, Math.PI * 2);
    }
  }
  return { side, main, dots };
}


export function createRoads() {
  const margin = 256, picture = createPicture(margin);
  const traced = new Set();
  const owners = [new Map(), new Map()];
  let previous = new Map();
  function set(rows, bridges = []) {
    const tiles = new Map(), changed = new Map(), dirty = new Set();
    const groups = rows.map((values, own) => sorted(values, tiles, own));
    // Bridge runs share their interior endpoints. Only join a road to
    // either bank, and end at the deck centre, not at a block boundary.
    const banks = new Set();
    for (const [x0, y0, x1, y1] of bridges) {
      for (const end of [key(Math.floor(x0), Math.floor(y0)), key(Math.floor(x1), Math.floor(y1))]) {
        if (!banks.delete(end)) banks.add(end);
      }
    }
    for (const end of banks) if (!tiles.has(end)) tiles.set(end, 2);
    // A changed endpoint can also change the last join in an adjoining
    // block, even if it belongs to a different realm.
    function spoil(from, to) {
      for (const [at, own] of from) {
        if (to.get(at) === own) continue;
        const y = Math.floor(at / STRIDE), x = at % STRIDE;
        // Rebuild paths by block, but only repaint the changed joins.
        const id = group(x, y), box = changed.get(id) ?? [x, y, x, y];
        box[0] = Math.min(box[0], x - 6); box[1] = Math.min(box[1], y - 6);
        box[2] = Math.max(box[2], x + 7); box[3] = Math.max(box[3], y + 7);
        changed.set(id, box);
        for (const dy of [-6, 6]) for (const dx of [-6, 6]) dirty.add(group(x + dx, y + dy));
      }
    }
    spoil(tiles, previous);
    spoil(previous, tiles);
    previous = tiles;
    owners.forEach((held, own) => {
      for (const id of dirty) {
        const row = groups[own].get(id);
        traced.delete(held.get(id));
        if (!row) { held.delete(id); continue; }
        held.set(id, block(id, row));
      }
    });
    if (tiles.size) picture.spoil(changed.values()); else picture.clear();
  }
  function paint(context, matrix, part) {
    owners.forEach((parts, own) => {
      const shown = [...parts.values()].filter(({ box }) => touches(matrix, box, context.canvas, 1, part));
      if (!shown.length) return;
      context.save();
      context.setTransform(matrix);
      context.globalAlpha = own ? .25 : 1;
      context.fillStyle = context.strokeStyle = COLOUR;
      for (const block of shown) {
        block.paths ??= trace(block, own, previous);
        traced.add(block);
        if (block.paths.dots) context.fill(block.paths.dots);
      }
      context.lineCap = 'round';
      for (const name of ['side', 'main']) {
        const path = new Path2D();
        for (const part of shown) path.addPath(part.paths[name]);
        context.lineWidth = name === 'main' ? .85 : .55;
        context.stroke(path);
      }
      context.restore();
    });
  }
  return {
    set,
    release() {
      picture.clear();
      for (const block of traced) block.paths = null;
      traced.clear();
    },
    draw(context, matrix) {
      for (const block of traced) if (!touches(matrix, block.box, context.canvas, margin + 1)) {
        block.paths = null;
        traced.delete(block);
      }
      if (owners.some(parts => parts.size)) picture.draw(context, matrix, 0, paint);
    },
  };
}
