// The far view's province map (#1970, design pick P2): each province is owned
// (yours, with a Town Center or Castle for a Governor to sit in), ungoverned
// (yours only through outlying buildings) or an enemy's. The holder of a
// province is the realm with the most buildings in it.
import { buildingKinds } from '/interface/menu/catalog.js';

const ROW = 10;
const SEATS = new Set(['TownCenter', 'Castle'].map(name => buildingKinds.indexOf(name)));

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

// Rows of ten: id, footprint x0 y0 x1 y1, kind, colour, owned, native id, owner.
// Returns province id -> { state: 'owned' | 'ungoverned' | 'enemy', colour }.
export function holders(values, grid, samples, side) {
  const counts = new Map();
  for (let at = 0; at + ROW <= values.length; at += ROW) {
    const x = (values[at + 1] + values[at + 3]) / 2, y = (values[at + 2] + values[at + 4]) / 2;
    const cx = Math.floor(x * samples / side), cy = Math.floor(y * samples / side);
    if (!(cx >= 0 && cy >= 0 && cx < samples && cy < samples)) continue;
    const id = grid[cy * samples + cx];
    if (!id) continue;
    const owner = values[at + 9];
    let province = counts.get(id);
    if (!province) counts.set(id, province = new Map());
    let seat = province.get(owner);
    if (!seat) province.set(owner, seat = { owner, count: 0, seat: false, owned: false, colour: values[at + 6] });
    seat.count++;
    seat.seat ||= SEATS.has(values[at + 5]);
    seat.owned ||= values[at + 7] === 1;
  }
  const result = new Map();
  for (const [id, province] of counts) {
    let top = null;
    for (const entry of province.values()) {
      if (!top || entry.count > top.count || (entry.count === top.count && entry.owner < top.owner)) top = entry;
    }
    const state = !top.owned ? 'enemy' : top.seat ? 'owned' : 'ungoverned';
    result.set(id, { state, colour: top.colour });
  }
  return result;
}

// Fill paths in sample-grid coordinates, one per class, and the dashed outline
// of the ungoverned provinces.
export function classPaths(grid, samples, held) {
  const fills = new Map();
  const outline = new Path2D();
  const at = (x, y) => (x < 0 || y < 0 || x >= samples || y >= samples ? 0 : grid[y * samples + x]);
  for (let y = 0; y < samples; y++) {
    let x = 0;
    while (x < samples) {
      const id = grid[y * samples + x];
      let end = x + 1;
      while (end < samples && grid[y * samples + end] === id) end++;
      const mark = id && held.get(id);
      if (mark) {
        const key = mark.state === 'ungoverned' ? 'ungoverned' : `${mark.state}:${mark.colour}`;
        let entry = fills.get(key);
        if (!entry) fills.set(key, entry = { state: mark.state, colour: mark.colour, path: new Path2D() });
        entry.path.rect(x, y, end - x, 1);
        if (mark.state === 'ungoverned') {
          for (let i = x; i < end; i++) {
            if (at(i, y - 1) !== id) { outline.moveTo(i, y); outline.lineTo(i + 1, y); }
            if (at(i, y + 1) !== id) { outline.moveTo(i, y + 1); outline.lineTo(i + 1, y + 1); }
          }
          if (at(x - 1, y) !== id) { outline.moveTo(x, y); outline.lineTo(x, y + 1); }
          if (at(end, y) !== id) { outline.moveTo(end, y); outline.lineTo(end, y + 1); }
        }
      }
      x = end;
    }
  }
  return { fills: [...fills.values()], outline };
}
