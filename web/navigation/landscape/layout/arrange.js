// Puts every symbol of the far view on one plane without overlap. The plane is
// the map itself in CSS px at the current zoom, not the screen: panning moves
// the camera over symbols that stay put, and no menu can push one away.
const CELL = 64, RING = 14, TURNS = 16;
// How far a symbol makes way for buildings before it stands on them.
const YIELD = 12 * RING;
const key = (x, y) => x * 1048576 + y;

// Rectangles by the cells of the plane they touch, four numbers each.
function createRects() {
  const cells = new Map();
  return {
    taken(x0, y0, x1, y1) {
      for (let x = Math.floor(x0 / CELL); x * CELL < x1; x++) for (let y = Math.floor(y0 / CELL); y * CELL < y1; y++) {
        const list = cells.get(key(x, y));
        if (list) for (let i = 0; i < list.length; i += 4) {
          if (list[i] < x1 && list[i + 2] > x0 && list[i + 1] < y1 && list[i + 3] > y0) return true;
        }
      }
      return false;
    },
    add(x0, y0, x1, y1) {
      for (let x = Math.floor(x0 / CELL); x * CELL < x1; x++) for (let y = Math.floor(y0 / CELL); y * CELL < y1; y++) {
        const at = key(x, y), list = cells.get(at);
        if (list) list.push(x0, y0, x1, y1); else cells.set(at, [x0, y0, x1, y1]);
      }
    },
  };
}

// symbols, most important first: { x, y (tiles), box: { half, above, below } }.
// Each gets `ax, ay` (its place on the ground) and `px, py` (where it is drawn).
// With `buildings` (rectangles that are already drawn) and the `view` around
// them, a symbol steps aside for a building when there is room close by and
// stays in the view that shows its ground. With `keep`, symbols placed before
// at this zoom stay where they are and only those that no longer may are moved.
export function arrange(symbols, unit, buildings = [], view = null, keep = false) {
  const free = createRects(), built = createRects(), loose = [];
  for (const rect of buildings) built.add(...rect);
  const shows = ({ ax, ay }) => view && ax >= view[0] && ay >= view[1] && ax <= view[2] && ay <= view[3];
  const within = (x0, y0, x1, y1) => x0 >= view[0] && y0 >= view[1] && x1 <= view[2] && y1 <= view[3];
  const tryAt = (symbol, x, y, aside, inside) => {
    const { half, above, below } = symbol.box, x0 = x - half, y0 = y - above, x1 = x + half, y1 = y + below;
    if (inside && !within(x0, y0, x1, y1)) return false;
    if (free.taken(x0, y0, x1, y1) || (aside && built.taken(x0, y0, x1, y1))) return false;
    free.add(x0, y0, x1, y1);
    symbol.px = x; symbol.py = y;
    return true;
  };
  const search = (symbol, limit, aside, inside) => {
    for (let away = 0; away <= limit; away += RING) if (place(symbol, away, (x, y) => tryAt(symbol, x, y, aside, inside))) return true;
    return false;
  };
  for (const symbol of symbols) {
    // One that found no room beside the buildings stands on them until it moves.
    if (!keep || symbol.px === undefined || !tryAt(symbol, symbol.px, symbol.py, !symbol.crowded, shows(symbol) && !symbol.outside)) loose.push(symbol);
  }
  for (const symbol of loose) {
    symbol.ax = (symbol.x - symbol.y) * unit; symbol.ay = (symbol.x + symbol.y) * unit / 2;
    symbol.crowded = symbol.outside = false;
    const inView = shows(symbol);
    if (view && search(symbol, YIELD, true, inView)) continue;
    symbol.crowded = true;
    if (inView && search(symbol, Math.max(view[2] - view[0], view[3] - view[1]), false, true)) continue;
    symbol.outside = inView;
    // The plane has no edge, so this search always ends.
    search(symbol, Infinity, false, false);
  }
  return symbols;
}

function place(symbol, distance, tryAt) {
  if (!distance) return tryAt(symbol.ax, symbol.ay);
  // Sideways first: labels under symbols make vertical neighbours harder to read.
  for (const [cos, sin] of WAYS) if (tryAt(symbol.ax + cos * distance, symbol.ay + sin * distance)) return true;
  return false;
}
const WAYS = Array.from({ length: TURNS }, (_, turn) => {
  const angle = (turn % 2 ? Math.PI : 0) + Math.floor(turn / 2) * Math.PI * 2 / TURNS;
  return [Math.cos(angle), Math.sin(angle)];
});
