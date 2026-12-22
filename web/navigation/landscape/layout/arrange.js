// Puts every symbol of the far view on one plane without overlap. The plane is
// the map itself in CSS px at the current zoom, not the screen: panning moves
// the camera over symbols that stay put, and no menu can push one away.
const CELL = 64, RING = 14, TURNS = 16;
// How far a symbol makes way for buildings before it stands on them.
const YIELD = 12 * RING;
const key = (x, y) => x * 1048576 + y;

// symbols, most important first: { x, y (tiles), box: { half, above, below } }.
// Each gets `ax, ay` (its place on the ground) and `px, py` (where it is drawn).
// With `buildings` (rectangles that are already drawn) and the `view` around
// them, a symbol steps aside for a building when there is room close by and
// stays in the view that shows its ground.
export function arrange(symbols, unit, buildings = [], view = null) {
  const free = new Map(), built = new Map();
  const each = (x0, y0, x1, y1, visit) => {
    for (let x = Math.floor(x0 / CELL); x * CELL < x1; x++) for (let y = Math.floor(y0 / CELL); y * CELL < y1; y++) {
      if (visit(key(x, y))) return true;
    }
    return false;
  };
  const taken = (cells, [x0, y0, x1, y1]) => each(x0, y0, x1, y1, at => cells.get(at)?.some(r =>
    r[0] < x1 && r[2] > x0 && r[1] < y1 && r[3] > y0));
  const occupy = (cells, rect) => each(...rect, at => { const list = cells.get(at); if (list) list.push(rect); else cells.set(at, [rect]); });
  for (const rect of buildings) occupy(built, rect);
  for (const symbol of symbols) {
    const { half, above, below } = symbol.box;
    symbol.ax = (symbol.x - symbol.y) * unit; symbol.ay = (symbol.x + symbol.y) * unit / 2;
    const inView = view && symbol.ax >= view[0] && symbol.ay >= view[1] && symbol.ax <= view[2] && symbol.ay <= view[3];
    const search = (limit, aside, within) => {
      const tryAt = (x, y) => {
        const rect = [x - half, y - above, x + half, y + below];
        if (taken(free, rect) || (aside && taken(built, rect))) return false;
        if (within && !(rect[0] >= view[0] && rect[1] >= view[1] && rect[2] <= view[2] && rect[3] <= view[3])) return false;
        occupy(free, rect);
        symbol.px = x; symbol.py = y;
        return true;
      };
      for (let away = 0; away <= limit; away += RING) if (place(symbol, away, tryAt)) return true;
      return false;
    };
    if (view && search(YIELD, true, inView)) continue;
    if (inView && search(Math.max(view[2] - view[0], view[3] - view[1]), false, true)) continue;
    // The plane has no edge, so this search always ends.
    search(Infinity, false, false);
  }
  return symbols;
}

function place(symbol, distance, tryAt) {
  if (!distance) return tryAt(symbol.ax, symbol.ay);
  // Sideways first: labels under symbols make vertical neighbours harder to read.
  for (let turn = 0; turn < TURNS; turn++) {
    const angle = (turn % 2 ? Math.PI : 0) + Math.floor(turn / 2) * Math.PI * 2 / TURNS;
    if (tryAt(symbol.ax + Math.cos(angle) * distance, symbol.ay + Math.sin(angle) * distance)) return true;
  }
  return false;
}
