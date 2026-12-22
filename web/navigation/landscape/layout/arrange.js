// Puts every symbol of the far view on one plane without overlap. The plane is
// the map itself in CSS px at the current zoom, not the screen: panning moves
// the camera over symbols that stay put, and no menu can push one away.
const CELL = 64, RING = 14, TURNS = 16;
const key = (x, y) => x * 1048576 + y;

// symbols, most important first: { x, y (tiles), box: { half, above, below } }.
// Each gets `ax, ay` (its place on the ground) and `px, py` (where it is drawn).
// `fixed` rectangles of the plane are kept free.
export function arrange(symbols, unit, fixed = []) {
  const cells = new Map();
  const each = (x0, y0, x1, y1, visit) => {
    for (let x = Math.floor(x0 / CELL); x * CELL < x1; x++) for (let y = Math.floor(y0 / CELL); y * CELL < y1; y++) {
      if (visit(key(x, y))) return true;
    }
    return false;
  };
  const taken = (x0, y0, x1, y1) => each(x0, y0, x1, y1, at => cells.get(at)?.some(r =>
    r[0] < x1 && r[2] > x0 && r[1] < y1 && r[3] > y0));
  const occupy = rect => each(...rect, at => { const list = cells.get(at); if (list) list.push(rect); else cells.set(at, [rect]); });
  fixed.forEach(occupy);
  for (const symbol of symbols) {
    const { half, above, below } = symbol.box;
    symbol.ax = (symbol.x - symbol.y) * unit; symbol.ay = (symbol.x + symbol.y) * unit / 2;
    const tryAt = (x, y) => {
      const rect = [x - half, y - above, x + half, y + below];
      if (taken(...rect)) return false;
      occupy(rect);
      symbol.px = x; symbol.py = y;
      return true;
    };
    // The plane has no edge, so the search always ends.
    for (let ring = 0; !place(symbol, ring * RING, tryAt); ring++);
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
