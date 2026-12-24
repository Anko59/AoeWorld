// Building footprints in squares of the map, so a redraw only submits the
// geometry near the camera. A square is made again when a building in it changed.
import { buildingKinds, nativeEntry } from '/interface/menu/catalog.js';
import { ROW, createCells, rowOf } from '/navigation/landscape/places/rows.js';

const SIDE = 128, STRIDE = 65536;
// Walls, gates and crossing foundations belong to the road switch.
const WALLS = new Set([7, 15, 20, 21, 22, 23]), FARM = 5;
const RANK = { 0: 9, 16: 8, 17: 6, 18: 5, 19: 5, 6: 4, 13: 4, 10: 4, 11: 4, 9: 4, 12: 3, 8: 3, 14: 3, 4: 2, 2: 2, 3: 2, 1: 1 };
const rankOf = row => (RANK[row[5]] ?? 1) * 2 + row[7];

function squareOf(rows, at) {
  for (let i = 0; i < ROW; i++) if (!Number.isFinite(rows[at + i])) return undefined;
  const kind = rows[at + 5], owned = rows[at + 7];
  if ((owned !== 0 && owned !== 1) || !(buildingKinds[kind] || nativeEntry(1, kind))
    || rows[at + 3] <= rows[at + 1] || rows[at + 4] <= rows[at + 2]) return undefined;
  return Math.floor(rows[at + 1] / SIDE) * STRIDE + Math.floor(rows[at + 2] / SIDE);
}

function open(rows, ids) {
  const bounds = [Infinity, Infinity, -Infinity, -Infinity];
  for (const id of ids) {
    const at = rowOf(rows, id);
    bounds[0] = Math.min(bounds[0], rows[at + 1]); bounds[1] = Math.min(bounds[1], rows[at + 2]);
    bounds[2] = Math.max(bounds[2], rows[at + 3]); bounds[3] = Math.max(bounds[3], rows[at + 4]);
  }
  return { bounds, ids, ready: false, plots: new Map(), walls: new Map(), farms: null, furrows: null, fields: 0, borders: 0, symbols: [] };
}

// Paths and symbols of a square, made when it first comes near the camera.
export function prepare(square, rows) {
  if (square.ready) return;
  square.ready = true;
  for (const id of square.ids) {
    const at = rowOf(rows, id), kind = rows[at + 5], colour = rows[at + 6];
    const x0 = rows[at + 1], y0 = rows[at + 2], x1 = rows[at + 3], y1 = rows[at + 4];
    if (WALLS.has(kind)) {
      const key = colour + rows[at + 7] * 0x1000000;
      let path = square.walls.get(key);
      if (!path) square.walls.set(key, path = new Path2D());
      path.rect(x0, y0, x1 - x0, y1 - y0);
    } else if (kind === FARM) {
      square.fields++;
      square.farms ??= new Path2D(); square.furrows ??= new Path2D();
      square.farms.rect(x0, y0, x1 - x0, y1 - y0);
      for (let n = 1; n < 4; n++) {
        const x = x0 + (x1 - x0) * n / 4;
        square.furrows.moveTo(x, y0); square.furrows.lineTo(x, y1);
      }
    } else {
      square.borders++;
      let path = square.plots.get(colour);
      if (!path) square.plots.set(colour, path = new Path2D());
      path.rect(x0, y0, x1 - x0, y1 - y0);
      const row = rows.slice(at, at + ROW);
      (square.symbols[rankOf(row)] ??= []).push(row);
    }
  }
}

// The most important buildings of these squares first, older ones before newer.
export function* symbolsOf(squares) {
  const ordered = squares.toSorted((a, b) => a.ids[0] - b.ids[0]);
  for (let rank = RANK[0] * 2 + 1; rank >= 0; rank--) {
    for (const { symbols } of ordered) if (symbols[rank]) yield* symbols[rank];
  }
}

export function createPlots() {
  const index = createCells(squareOf), squares = new Map();
  return {
    add: index.add, remove: index.remove,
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
