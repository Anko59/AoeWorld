// The resources of the map as its chart lists them, kept in the chart's own
// rows of two words: `kind | count << 3 | x << 10`, then `y`. A large world has
// very many, so none of them is an object. Trees come as stands: one row for
// the trees of a square of `side` tiles, at its centre.
const WOOD = 1, SHOWN = 1 << 30, NONE = -1;

export function createStock(rows, side, pixels) {
  const size = rows.length >>> 1;
  let bits = 4;
  while (1 << bits < size * 1.5) bits++;
  // Rows by tile: open addressing, a row's number plus one, 0 where free.
  const slots = new Int32Array(1 << bits), mask = slots.length - 1;
  // Rows under unexplored ground: the first of each fog pixel, then row to row.
  // Only an actual hidden row needs the per-pixel lists. Rebuild them
  // on the next fogged recount instead of keeping them across a reveal.
  let first = null, next = null;
  const tileX = at => rows[at * 2] >>> 10, tileY = at => rows[at * 2 + 1] & ~SHOWN;
  const kind = at => rows[at * 2] & 7, middle = tile => Math.floor(tile / side) * side + side / 2;
  // Where a node's row is listed, or would be.
  function look(x, y, wood) {
    const mixed = Math.imul(Math.imul(x, 0x9e3779b1) ^ (y * 2 + (wood ? 1 : 0)), 0x85ebca6b);
    for (let n = (mixed ^ mixed >>> 15) & mask; ; n = n + 1 & mask) {
      const at = slots[n] - 1;
      if (at < 0 || (tileX(at) === x && tileY(at) === y && (kind(at) === WOOD) === wood)) return n;
    }
  }
  return {
    size, kind,
    x: at => tileX(at) + .5, y: at => tileY(at) + .5,
    count: at => rows[at * 2] >>> 3 & 127,
    change(at, n) { rows[at * 2] += n * 8; },
    shown: at => (rows[at * 2 + 1] & SHOWN) !== 0,
    show(at, shown) { rows[at * 2 + 1] = shown ? rows[at * 2 + 1] | SHOWN : rows[at * 2 + 1] & ~SHOWN; },
    // Yields after every row, so that the work can be cut into steps.
    *index() {
      for (let at = 0; at < size; at++) { slots[look(tileX(at), tileY(at), kind(at) === WOOD)] = at + 1; yield; }
    },
    // The row of the node on a tile, or of the stand its tree belongs to; -1 without.
    find(x, y) {
      const node = slots[look(x, y, false)] - 1;
      return node >= 0 ? node : slots[look(middle(x), middle(y), true)] - 1;
    },
    // Rows that wait for their ground to be explored.
    get hiddenBytes() { return first ? first.byteLength + next.byteLength : 0; },
    hide(at, pixel) {
      first ??= new Int32Array(pixels).fill(NONE);
      next ??= new Int32Array(size);
      next[at] = first[pixel]; first[pixel] = at;
    },
    // Takes the rows of a pixel off the list: its first one, or -1. `after` follows them.
    release(pixel) { const at = first[pixel]; first[pixel] = NONE; return at; },
    hidden: pixel => first !== null && first[pixel] !== NONE,
    after: at => next[at],
    forget() { first = next = null; },
  };
}
