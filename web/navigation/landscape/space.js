// One screen-space occupancy grid (CSS pixels) shared by every far-view layer
// so labels never cover a symbol or each other. Each cell holds the id of the piece that owns it;
// -1 is reserved HUD. Cost is proportional to the rectangle area, never to the
// number of units or buildings behind a symbol.
const CW = 10, CH = 8;
// Occupancy is kept in whole cells: this far apart, two pieces never share one.
export const CLEAR = CH;
export function createSpace() {
  // Dense viewport cells avoid allocating a Map entry for every covered
  // 10x8 rectangle. Keep signed HUD ids and zero (the first settlement).
  const EMPTY = -2147483648, PAD = 32;
  const boxes = [], namedRealms = new Set();
  let wide, high, failed;
  let cells = new Int32Array(), columns = 0, rows = 0;
  function clear(width = 1280, height = 720) {
    failed = 0; wide = width; high = height; boxes.length = 0; namedRealms.clear();
    columns = Math.ceil(width / CW) + PAD * 2;
    rows = Math.ceil(height / CH) + PAD * 2;
    if (cells.length < columns * rows) cells = new Int32Array(columns * rows);
    cells.fill(EMPTY, 0, columns * rows);
  }
  clear();
  function owner(x0, y0, x1, y1) {
    const a = Math.max(0, Math.floor(x0 / CW) + PAD), b = Math.max(0, Math.floor(y0 / CH) + PAD);
    const c = Math.min(columns, Math.ceil(x1 / CW) + PAD), d = Math.min(rows, Math.ceil(y1 / CH) + PAD);
    for (let x = a; x < c; x++) for (let i = x * rows + b; i < x * rows + d; i++) {
      if (cells[i] !== EMPTY) return cells[i];
    }
    return undefined;
  }
  return {
    clear, owner, boxes, namedRealms,
    get failed() { return failed; },
    // Distances from the world anchor to the painted edges, in CSS pixels.
    // Probe outward on the viewport grid only after grouping like symbols.
    // A failed search never grants permission to draw over a neighbour.
    place(px, py, half, above, below, id, kind) {
      const left = half, right = wide - half, top = above, bottom = high - below;
      if (left > right || top > bottom) { failed++; return null; }
      const cx = Math.max(left, Math.min(right, px)), cy = Math.max(top, Math.min(bottom, py));
      const tryAt = (x, y) => {
        if (x < left || x > right || y < top || y > bottom) return null;
        if (owner(x - half, y - above, x + half, y + below) !== undefined) return null;
        this.take(x - half, y - above, x + half, y + below, id, kind);
        return [x, y];
      };
      const here = tryAt(cx, cy);
      if (here) return here;
      for (let d = 10; d <= Math.max(wide, high); d += 10) {
        for (let i = 0; i <= d; i += 10) {
          for (const sign of i ? [-1, 1] : [1]) {
            const offset = sign * i;
            const spot = tryAt(cx + offset, cy - d) || tryAt(cx + offset, cy + d)
              || tryAt(cx - d, cy + offset) || tryAt(cx + d, cy + offset);
            if (spot) return spot;
          }
        }
      }
      failed++;
      return null;
    },
    free(x0, y0, x1, y1) { return owner(x0, y0, x1, y1) === undefined; },
    take(x0, y0, x1, y1, id, kind = id >= 0 ? 'building' : 'label') {
      if (kind !== 'hud' && kind !== 'card') boxes.push({ kind, x0, y0, x1, y1 });
      const a = Math.max(0, Math.floor(x0 / CW) + PAD), b = Math.max(0, Math.floor(y0 / CH) + PAD);
      const c = Math.min(columns, Math.ceil(x1 / CW) + PAD), d = Math.min(rows, Math.ceil(y1 / CH) + PAD);
      for (let x = a; x < c; x++) for (let i = x * rows + b; i < x * rows + d; i++) {
        if (cells[i] === EMPTY) cells[i] = id;
      }
    },
    at(x, y) { return owner(x, y, x + 1e-6, y + 1e-6); },
  };
}

// IntersectionObserver delivers viewport rectangles after layout, including the
// hidden controls that a zoom just revealed. The bottom menu is measured panel by
// panel: its frame is a clear full-width strip that hides nothing. Re-observe at HUD cadence because
// a fully visible panel can move without crossing an intersection threshold.
// Every panel that can lie over the far view.
export const PANELS = '#strategic-cockpit,#cockpit-details,#far-dock,#general-panel,#bottom-panel > section,#strategic-map-key,#strategic-label,#performance-overlay,#scoreboard,#kingdom-activity,#governor-panel,#manager-card,#minimap';

export function observeHud(initialScene, changed) {
  let scene = initialScene, cssWidth = scene.clientWidth, rects = [];
  let measuredAt = -Infinity, pending = false;
  const observer = new IntersectionObserver(entries => {
    observer.disconnect();
    pending = false;
    const next = [];
    let width = cssWidth;
    for (const { target, boundingClientRect: r } of entries) {
      if (target === scene) {
        if (r.width > 0) width = r.width;
      } else if (r.width && r.height) next.push([r.left - 4, r.top - 4, r.right + 4, r.bottom + 4]);
    }
    const moved = next.length !== rects.length || next.some((r, i) => r.some((v, j) => v !== rects[i][j]));
    if (moved || width !== cssWidth) { rects = next; cssWidth = width; changed(); }
  });
  return {
    invalidate() { measuredAt = -Infinity; },
    sample(current, now) {
      if (pending || (current === scene && now - measuredAt < 250)) return;
      scene = current; measuredAt = now; pending = true;
      observer.observe(scene);
      for (const panel of document.querySelectorAll(PANELS)) observer.observe(panel);
    },
    scale(width) { return (cssWidth || width) / width; },
    reserve(space) { for (const r of rects) space.take(...r, -1, 'hud'); },
  };
}
