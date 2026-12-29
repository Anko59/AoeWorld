// The buildings of the far view as rows of ten: id, footprint x0 y0 x1 y1,
// kind, colour, owned, native id, owner. A large world has 180,000 of them and
// a few change at every update, so what is derived from them follows the rows
// that changed instead of being made again.
export const ROW = 10;

// Leave room for new sites. Give back spare storage after a large view contracts.
const storage = length => new Float64Array(Math.ceil(length / ROW * 1.25) * ROW);
const resize = (buffer, length) => length > buffer.length || length * 4 < buffer.length;

// Borrow already sorted input for the comparison, before overwriting the owned rows.
export function sortedRows(values) {
  const length = values.length - values.length % ROW;
  let last = -Infinity, sorted = true;
  for (let at = 0; sorted && at < length; at += ROW) {
    sorted = values[at] > last && values[at] < Infinity;
    last = values[at];
  }
  if (sorted) return length === values.length ? values : values.slice(0, length);
  // The client sends them in order. Of anything else the last row of an id counts.
  const places = new Map();
  for (let at = 0; at < length; at += ROW) if (Number.isFinite(values[at])) places.set(values[at], at);
  const order = [...places].sort((a, b) => a[0] - b[0]);
  const buffer = new Float64Array(order.length * ROW);
  order.forEach(([, from], n) => { for (let i = 0; i < ROW; i++) buffer[n * ROW + i] = values[from + i]; });
  return buffer;
}

export function storeRows(buffer, rows) {
  if (resize(buffer, rows.length)) buffer = storage(rows.length);
  buffer.set(rows);
  return { buffer, rows: buffer.subarray(0, rows.length) };
}

// Calls `gone(rows, at)` for rows of `before` that are not in `after` as they
// were, and `come(rows, at)` for their successors and the new ones.
export function eachChange(before, after, gone, come) {
  let a = 0, b = 0;
  while (a < before.length || b < after.length) {
    const left = a < before.length ? before[a] : Infinity, right = b < after.length ? after[b] : Infinity;
    if (left === right) {
      let i = 1;
      while (i < ROW && before[a + i] === after[b + i]) i++;
      if (i < ROW) { gone(before, a); come(after, b); }
      a += ROW; b += ROW;
    } else if (left < right) { gone(before, a); a += ROW; } else { come(after, b); b += ROW; }
  }
}

// Changes the kept rows in place, telling of each as eachChange() does.
export function patchRows({ buffer, rows }, changed, ids, gone, come) {
  let length = rows.length;
  const copy = (from, at) => { for (let i = 0; i < ROW; i++) buffer[at + i] = changed[from + i]; };
  const added = [];
  for (let from = 0; from + ROW <= changed.length; from += ROW) {
    const at = rowOf(rows, changed[from]);
    if (at < length && rows[at] === changed[from]) { gone(rows, at); copy(from, at); come(rows, at); } else added.push(from);
  }
  const left = [...ids].map(id => [id, rowOf(rows, id)]).filter(([id, at]) => at < length && rows[at] === id)
    .map(([, at]) => at).sort((a, b) => a - b);
  for (const at of left) gone(rows, at);
  left.forEach((at, n) => buffer.copyWithin(at - n * ROW, at + ROW, left[n + 1] ?? length));
  length -= left.length * ROW;
  const total = length + added.length * ROW;
  if (resize(buffer, total)) {
    const next = storage(total);
    next.set(buffer.subarray(0, length)); buffer = next;
  }
  // From the back: every row moves once. New buildings mostly go last.
  const kept = buffer.subarray(0, length);
  for (let n = added.length - 1, end = length; n >= 0; n--) {
    const at = rowOf(kept.subarray(0, end), changed[added[n]]);
    buffer.copyWithin(at + (n + 1) * ROW, at, end);
    copy(added[n], at + n * ROW); come(buffer, at + n * ROW);
    end = at;
  }
  return { buffer, rows: buffer.subarray(0, total) };
}

// Where the row of a building starts, or where it belongs.
export function rowOf(rows, id) {
  let low = 0, high = rows.length / ROW;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (rows[middle * ROW] < id) low = middle + 1; else high = middle;
  }
  return low * ROW;
}

// Ids of the buildings in each cell of the map, in order. `keyOf(rows, at)` is
// undefined for a row that does not count. `dirty` are the cells that changed
// since the reader last cleared it.
export function createCells(keyOf) {
  const cells = new Map(), dirty = new Set();
  const placeOf = (ids, id) => {
    let low = 0, high = ids.length;
    // New buildings have the highest ids.
    if (high && ids[high - 1] < id) return high;
    while (low < high) { const middle = (low + high) >> 1; if (ids[middle] < id) low = middle + 1; else high = middle; }
    return low;
  };
  return {
    cells, dirty,
    add(rows, at) {
      const key = keyOf(rows, at);
      if (key === undefined) return;
      let ids = cells.get(key);
      if (!ids) cells.set(key, ids = []);
      ids.splice(placeOf(ids, rows[at]), 0, rows[at]);
      dirty.add(key);
    },
    remove(rows, at) {
      const key = keyOf(rows, at), ids = cells.get(key);
      if (!ids) return;
      ids.splice(placeOf(ids, rows[at]), 1);
      if (!ids.length) cells.delete(key);
      dirty.add(key);
    },
  };
}
