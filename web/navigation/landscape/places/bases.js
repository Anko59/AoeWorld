// Settlements: connected 20-tile cells of one owner. A change in a cell only
// joins or splits the settlements it touches.
import { buildingKinds, nativeEntry } from '/interface/menu/catalog.js';
import { ROW, createCells, rowOf } from '/navigation/landscape/places/rows.js';

export const CAPITAL_MIN = 80;  // buildings: the main settlement of a realm above this is its capital
export const CITY_MIN = 220;
export const TOWN_MIN = 60;
const CELL = 20, STRIDE = 4096;
const kindIndex = name => buildingKinds.indexOf(name);
export const TOWN_CENTER = kindIndex('TownCenter'), HOUSE = kindIndex('House'), CASTLE = kindIndex('Castle');
const ICONS = new Set([TOWN_CENTER, HOUSE, CASTLE]);
// Roads, bridges, walls, gates and fish traps shape a place; they do not make it bigger.
const SKIP = new Set(['PalisadeWall', 'PalisadeGate', 'Bridge', 'StoneWall', 'StoneGate', 'Road', 'FishTrap'].map(kindIndex));

export const baseTier = (size, capital) => capital && size > CAPITAL_MIN ? 0 : size >= CITY_MIN ? 1 : size >= TOWN_MIN ? 2 : 3;

function cellOf(rows, at) {
  for (let i = 0; i < ROW; i++) if (!Number.isFinite(rows[at + i])) return undefined;
  const kind = rows[at + 5], owned = rows[at + 7];
  if ((owned !== 0 && owned !== 1) || rows[at + 3] <= rows[at + 1]
    || !(buildingKinds[kind] || nativeEntry(1, kind)) || SKIP.has(kind)) return undefined;
  const cx = Math.floor((rows[at + 1] + rows[at + 3]) / 2 / CELL), cy = Math.floor((rows[at + 2] + rows[at + 4]) / 2 / CELL);
  if (!(cx >= 0 && cx < STRIDE && cy >= 0 && cy < STRIDE)) return undefined;
  return (rows[at + 9] * STRIDE + cy) * STRIDE + cx;
}

// What the buildings of one cell add up to; the first of a kind gives its picture.
function sum(rows, key, ids) {
  const first = rowOf(rows, ids[0]), cx = key % STRIDE;
  const cell = { key, cx, cy: Math.floor(key / STRIDE) % STRIDE, first: ids[0], owner: rows[first + 9], colour: rows[first + 6],
    owned: rows[first + 7], count: ids.length, x: 0, y: 0, main: Infinity, natives: new Map(), base: null };
  for (const id of ids) {
    const at = rowOf(rows, id), kind = rows[at + 5];
    cell.x += (rows[at + 1] + rows[at + 3]) / 2; cell.y += (rows[at + 2] + rows[at + 4]) / 2;
    if (kind === TOWN_CENTER) cell.main = Math.min(cell.main, id);
    if (ICONS.has(kind) && !cell.natives.has(kind)) cell.natives.set(kind, rows[at + 8]);
  }
  return cell;
}

export function createBases() {
  const index = createCells(cellOf), cells = new Map(), bases = new Set();
  let list = [];
  function around({ cx, cy, owner }, visit) {
    for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
      if (cx + dx < 0 || cx + dx >= STRIDE || !(dx || dy)) continue;
      const other = cells.get((owner * STRIDE + cy + dy) * STRIDE + cx + dx);
      if (other) visit(other);
    }
  }
  // One settlement from all cells that connect to this one.
  function join(start) {
    const base = { owner: start.owner, colour: start.colour, owned: start.owned, size: 0, x: 0, y: 0, main: Infinity,
      natives: new Map(), tier: 3, cells: [start] };
    start.base = base;
    for (let at = 0; at < base.cells.length; at++) {
      around(base.cells[at], other => { if (!other.base) { other.base = base; base.cells.push(other); } });
    }
    base.cells.sort((a, b) => a.first - b.first);
    for (const cell of base.cells) {
      base.size += cell.count; base.x += cell.x; base.y += cell.y; base.main = Math.min(base.main, cell.main);
      for (const [kind, native] of cell.natives) if (!base.natives.has(kind)) base.natives.set(kind, native);
    }
    base.x /= base.size; base.y /= base.size;
    bases.add(base);
  }
  function rank() {
    list = [...bases].sort((a, b) => a.owner - b.owner || b.size - a.size || a.x - b.x || a.y - b.y);
    // A realm's capital holds its first Town Center, or is its largest settlement.
    const capitals = new Map();
    for (const base of list) {
      const held = capitals.get(base.owner);
      if (!held || base.main < held.main) capitals.set(base.owner, base);
    }
    for (const base of list) {
      base.tier = baseTier(base.size, capitals.get(base.owner) === base);
      // Promote fortified villages before marker placement is ranked.
      base.markerTier = base.tier === 3 && (base.natives.has(CASTLE) || base.natives.has(TOWN_CENTER)) ? 1 : base.tier;
    }
  }
  return {
    add: index.add, remove: index.remove,
    // The settlements of `rows`, which add() and remove() were told of.
    list(rows) {
      if (!index.dirty.size) return list;
      const broken = new Set(), loose = [];
      for (const key of index.dirty) {
        const before = cells.get(key), ids = index.cells.get(key);
        if (before) broken.add(before.base);
        if (!ids) { cells.delete(key); continue; }
        const cell = sum(rows, key, ids);
        cells.set(key, cell); loose.push(cell);
      }
      index.dirty.clear();
      // A new cell can connect settlements that stood apart.
      for (const cell of loose) around(cell, ({ base }) => { if (base) broken.add(base); });
      for (const base of broken) {
        bases.delete(base);
        for (const cell of base.cells) if (cells.get(cell.key) === cell) { cell.base = null; loose.push(cell); }
      }
      for (const cell of loose) if (!cell.base) join(cell);
      rank();
      return list;
    },
  };
}
