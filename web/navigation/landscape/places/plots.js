// Building footprints in squares of the map, so a redraw only submits the
// geometry near the camera. A square is made again when a building in it changed.
import { knownBuilding } from '/interface/menu/catalog.js';
import { ROW, createCells, rowOf } from '/navigation/landscape/places/rows.js';

const SIDE = 128, STRIDE = 65536;
// Walls, gates and crossing foundations belong to the road switch.
const WALLS = new Set([7, 15, 20, 21, 22, 23]), FARM = 5;
const RANK = { 0: 9, 16: 8, 17: 6, 18: 5, 19: 5, 6: 4, 13: 4, 10: 4, 11: 4, 9: 4, 12: 3, 8: 3, 14: 3, 4: 2, 2: 2, 3: 2, 1: 1 };
const rankOf = row => (RANK[row[5]] ?? 1) * 2 + row[7];

function squareOf(rows, at) {
  for (let i = 0; i < ROW; i++) if (!Number.isFinite(rows[at + i])) return undefined;
  const kind = rows[at + 5], owned = rows[at + 7];
  if ((owned !== 0 && owned !== 1) || !knownBuilding(kind)
    || rows[at + 3] <= rows[at + 1] || rows[at + 4] <= rows[at + 2]) return undefined;
  return Math.floor(rows[at + 1] / SIDE) * STRIDE + Math.floor(rows[at + 2] / SIDE);
}

function open(rows, ids) {
  const bounds = [Infinity, Infinity, -Infinity, -Infinity];
  const wallIds = [];
  let fields = 0;
  for (const id of ids) {
    const at = rowOf(rows, id);
    bounds[0] = Math.min(bounds[0], rows[at + 1]); bounds[1] = Math.min(bounds[1], rows[at + 2]);
    bounds[2] = Math.max(bounds[2], rows[at + 3]); bounds[3] = Math.max(bounds[3], rows[at + 4]);
    if (WALLS.has(rows[at + 5])) wallIds.push(id);
    else if (rows[at + 5] === FARM) fields++;
  }
  return { bounds, ids, wallIds, fields, borders: ids.length - fields - wallIds.length, walls: null, detail: null };
}

// Walls remain visible even when the towns stand for whole settlements.
function wallPaths(ids, rows) {
  const walls = new Map();
  for (const id of ids) {
    const at = rowOf(rows, id), key = rows[at + 6] + rows[at + 7] * 0x1000000;
    let path = walls.get(key);
    if (!path) walls.set(key, path = new Path2D());
    const x = rows[at + 1], y = rows[at + 2];
    path.rect(x, y, rows[at + 3] - x, rows[at + 4] - y);
  }
  return walls;
}

// Only the closer marker range needs individual houses and farm furrows.
function individualPlots(ids, rows) {
  const detail = { plots: new Map(), farms: null, furrows: null, symbols: [] };
  for (const id of ids) {
    const at = rowOf(rows, id), kind = rows[at + 5], colour = rows[at + 6];
    if (WALLS.has(kind)) continue;
    const x0 = rows[at + 1], y0 = rows[at + 2], x1 = rows[at + 3], y1 = rows[at + 4];
    if (kind === FARM) {
      detail.farms ??= new Path2D(); detail.furrows ??= new Path2D();
      detail.farms.rect(x0, y0, x1 - x0, y1 - y0);
      for (let n = 1; n < 4; n++) {
        const x = x0 + (x1 - x0) * n / 4;
        detail.furrows.moveTo(x, y0); detail.furrows.lineTo(x, y1);
      }
    } else {
      let path = detail.plots.get(colour);
      if (!path) detail.plots.set(colour, path = new Path2D());
      path.rect(x0, y0, x1 - x0, y1 - y0);
      const row = rows.slice(at, at + ROW);
      (detail.symbols[rankOf(row)] ??= []).push(row);
    }
  }
  return detail;
}

// Keep paths and copied symbol rows only for the current drawing window.
export function prepare(square, rows, buildings, roads) {
  if (!buildings) square.detail = null;
  else square.detail ??= individualPlots(square.ids, rows);
  if (!roads) square.walls = null;
  else if (square.wallIds.length) square.walls ??= wallPaths(square.wallIds, rows);
}

// The most important buildings of these squares first, older ones before newer.
export function* symbolsOf(squares) {
  const ordered = squares.toSorted((a, b) => a.ids[0] - b.ids[0]);
  for (let rank = RANK[0] * 2 + 1; rank >= 0; rank--) {
    for (const { detail } of ordered) if (detail.symbols[rank]) yield* detail.symbols[rank];
  }
}

export function createPlots() {
  const index = createCells(squareOf), squares = new Map();
  return {
    add: index.add, remove: index.remove,
    // Individual footprints with retained geometry, including the sprite margin.
    retained() {
      let count = 0;
      for (const square of squares.values()) {
        if (square.detail) count += square.fields + square.borders;
        if (square.walls) count += square.wallIds.length;
      }
      return count;
    },
    release() {
      for (const square of squares.values()) square.detail = square.walls = null;
    },
    squares(rows) {
      for (const key of index.dirty) {
        const ids = index.cells.get(key);
        if (ids) squares.set(key, open(rows, ids)); else squares.delete(key);
      }
      index.dirty.clear();
      return squares.values();
    },
  };
}
