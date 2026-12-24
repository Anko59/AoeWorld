// The far view's province map (#1970, design pick P2): a province with your
// Governor seated in it is owned. Otherwise the realm with the most buildings
// holds it: ungoverned if that is you, else an enemy's.
const ROW = 10;

// Decode the run-length `[id, length]` cells into a row-major id grid.
export function decodeCells(cells, samples) {
  const grid = new Uint32Array(samples * samples);
  let at = 0;
  for (const [id, length] of cells) {
    if (!Number.isInteger(length) || length < 1 || at + length > grid.length
      || !Number.isInteger(id) || id < 0 || id > 0xffffffff) throw new Error('Invalid province cells');
    grid.fill(id, at, at + length);
    at += length;
  }
  if (at !== grid.length) throw new Error('Invalid province cells');
  return grid;
}

// Adds `n` (1 or -1) for the building at `at` to the buildings each realm has
// in its province. Rows of ten: id, footprint x0 y0 x1 y1, kind, colour, owned,
// native id, owner.
export function tally(counts, values, at, grid, samples, side, n) {
  const x = (values[at + 1] + values[at + 3]) / 2, y = (values[at + 2] + values[at + 4]) / 2;
  const cx = Math.floor(x * samples / side), cy = Math.floor(y * samples / side);
  const id = cx >= 0 && cy >= 0 && cx < samples && cy < samples && grid[cy * samples + cx];
  if (!id) return;
  const owner = values[at + 9];
  let province = counts.get(id);
  if (!province) counts.set(id, province = new Map());
  let seat = province.get(owner);
  if (!seat) province.set(owner, seat = { owner, count: 0, owned: false, colour: 0 });
  seat.count += n;
  if (n > 0) { seat.owned = values[at + 7] === 1; seat.colour = values[at + 6]; }
  if (!seat.count) province.delete(owner);
  if (!province.size) counts.delete(id);
}

export function countBuildings(values, grid, samples, side) {
  const counts = new Map();
  for (let at = 0; at + ROW <= values.length; at += ROW) tally(counts, values, at, grid, samples, side, 1);
  return counts;
}

// Returns province id -> { state: 'owned' | 'ungoverned' | 'enemy', colour }.
export const holders = (values, grid, samples, side, governed) => holdersOf(countBuildings(values, grid, samples, side), governed);
export function holdersOf(counts, governed) {
  const result = new Map();
  for (const [id, province] of counts) {
    let top = null;
    for (const entry of province.values()) {
      if (!top || entry.count > top.count || (entry.count === top.count && entry.owner < top.owner)) top = entry;
    }
    // A Governor makes the province yours however many buildings a rival has.
    const mine = governed.has(id) && [...province.values()].find(entry => entry.owned);
    const state = mine ? 'owned' : top.owned ? 'ungoverned' : 'enemy';
    result.set(id, { state, colour: (mine || top).colour });
  }
  return result;
}

const sameHolder = (a, b) => a?.state === b.state && a.colour === b.colour;
export const sameHolders = (a, b) => a.size === b.size && [...b].every(([id, held]) => sameHolder(a.get(id), held));

// Fill paths in sample-grid coordinates, one per class.
export function classPaths(grid, samples, held) {
  const fills = new Map();
  for (let y = 0; y < samples; y++) {
    let x = 0;
    while (x < samples) {
      const id = grid[y * samples + x];
      let end = x + 1;
      while (end < samples && grid[y * samples + end] === id) end++;
      const mark = id && held.get(id);
      if (mark) {
        const key = `${mark.state}:${mark.colour}`;
        let entry = fills.get(key);
        if (!entry) fills.set(key, entry = { state: mark.state, colour: mark.colour, path: new Path2D() });
        entry.path.rect(x, y, end - x, 1);
      }
      x = end;
    }
  }
  return [...fills.values()];
}
