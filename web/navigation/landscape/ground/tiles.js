// A set of tiles, such as those the viewer knows to be felled: one bit per
// tile, in blocks as wide as the finest square of ground.
import { SIDE, STRIDE } from '/navigation/landscape/ground/paint.js';
import { FARM } from '/navigation/landscape/places/plots.js';

// The `x, y` pairs of the tiles under the building row at `at`, if it is a farm.
export function farmTiles(rows, at) {
  const tiles = [];
  if (rows[at + 5] !== FARM) return tiles;
  for (let y = rows[at + 2]; y < rows[at + 4]; y++) for (let x = rows[at + 1]; x < rows[at + 3]; x++) tiles.push(x, y);
  return tiles;
}

const id = (bx, by) => by * 65536 + bx;

export function createTiles() {
  const blocks = new Map();
  return {
    get bytes() { return blocks.size * SIDE * SIDE / 8; },
    // Applies `x, y` pairs and returns for each block that changed how many
    // tiles did and the box `[x0, y0, x1, y1]` they lie in.
    change(joined, left) {
      const changed = new Map();
      for (const [tiles, held] of [[joined, true], [left, false]]) {
        for (let i = 0; i + 1 < tiles.length; i += 2) {
          const x = tiles[i], y = tiles[i + 1], bx = Math.floor(x / SIDE), by = Math.floor(y / SIDE), key = id(bx, by);
          let block = blocks.get(key);
          if (!block) { if (!held) continue; blocks.set(key, block = new Uint8Array(SIDE * SIDE / 8)); }
          const bit = (y - by * SIDE) * SIDE + x - bx * SIDE;
          if (held) block[bit >> 3] |= 1 << (bit & 7); else block[bit >> 3] &= ~(1 << (bit & 7));
          const entry = changed.get(key);
          if (!entry) { changed.set(key, { tiles: 1, box: [x, y, x, y] }); continue; }
          const { box } = entry;
          entry.tiles++;
          box[0] = Math.min(box[0], x); box[1] = Math.min(box[1], y); box[2] = Math.max(box[2], x); box[3] = Math.max(box[3], y);
        }
      }
      // Regrowth or a replacement map can empty a block. Still return
      // its damage box so any cached picture of the last tree is repainted.
      if (left.length) for (const key of changed.keys()) {
        if (!blocks.get(key).some(Boolean)) blocks.delete(key);
      }
      return [...changed.values()];
    },
    // Tiles of the set in each sample of a square, its border included.
    counts({ level, x, y }) {
      const counts = new Uint16Array(STRIDE * STRIDE), size = 2 ** level;
      const x0 = (x * SIDE - 1) * size, y0 = (y * SIDE - 1) * size, span = STRIDE * size;
      for (let by = Math.floor(y0 / SIDE); by * SIDE < y0 + span; by++) for (let bx = Math.floor(x0 / SIDE); bx * SIDE < x0 + span; bx++) {
        const block = blocks.get(id(bx, by));
        if (!block) continue;
        for (let byte = 0; byte < block.length; byte++) {
          for (let bits = block[byte]; bits; bits &= bits - 1) {
            const bit = byte * 8 + 31 - Math.clz32(bits & -bits);
            const sx = Math.floor((bx * SIDE + bit % SIDE - x0) / size), sy = Math.floor((by * SIDE + Math.floor(bit / SIDE) - y0) / size);
            if (sx >= 0 && sy >= 0 && sx < STRIDE && sy < STRIDE) counts[sy * STRIDE + sx]++;
          }
        }
      }
      return counts;
    },
  };
}
