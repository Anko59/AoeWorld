// Counts of resources by kind in square cells of the map. With the whole map
// explored there are very many, so they are numbers in arrays, and only the
// cells near the view are handed out as items.
const SPAN = 4096, KINDS = 5;

// With `room` for the cells that are expected, they are never moved at once.
export function createCells(side, room = 0) {
  const length = Math.max(1024, room);
  let bits = 11, size = 0;
  while (1 << bits < length * 1.5) bits++;
  // What each cell counts, and the centre of it.
  let keys = new Int32Array(length), counts = new Int32Array(length);
  let xs = new Float64Array(length), ys = new Float64Array(length);
  // Cells by key: open addressing, a cell's number plus one, 0 where free.
  let slots = new Int32Array(1 << bits);
  function look(key) {
    const mask = slots.length - 1, mixed = Math.imul(key, 0x9e3779b1);
    let n = (mixed ^ mixed >>> 15) & mask;
    while (slots[n] && keys[slots[n] - 1] !== key) n = n + 1 & mask;
    return n;
  }
  function widen() {
    const length = Math.ceil(size * 1.5);
    const wider = old => { const next = new old.constructor(length); next.set(old); return next; };
    keys = wider(keys); counts = wider(counts); xs = wider(xs); ys = wider(ys);
    if (length * 1.5 <= slots.length) return;
    slots = new Int32Array(slots.length * 2);
    for (let at = 0; at < size; at++) slots[look(keys[at])] = at + 1;
  }
  return {
    // `n` more, or fewer, of a kind at a place in tiles.
    add(kind, x, y, n) {
      const key = (Math.floor(y / side) * SPAN + Math.floor(x / side)) * KINDS + kind;
      let slot = look(key), at = slots[slot] - 1;
      if (at < 0) {
        if (n <= 0) return;
        if (size === keys.length) { widen(); slot = look(key); }
        at = size++; slots[slot] = at + 1; keys[at] = key;
      }
      const total = counts[at] + n;
      if (!counts[at]) { xs[at] = x; ys[at] = y; }
      // A cut node leaves the centre where it was.
      else if (n > 0) { xs[at] += (x - xs[at]) * n / total; ys[at] += (y - ys[at]) * n / total; }
      counts[at] = Math.max(0, total);
    },
    // Items for the grouping rule, of the cells whose centre `near(x, y)` accepts.
    visit(near, add) {
      const item = {};
      for (let at = 0; at < size; at++) {
        const count = counts[at], x = xs[at], y = ys[at];
        if (!count || !near(x, y)) continue;
        item.x = x; item.y = y; item.side = keys[at] % KINDS;
        item.count = item.weight = count;
        add(item);
      }
    },
  };
}
