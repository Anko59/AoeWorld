// One screen-space occupancy grid (CSS pixels) shared by every far-view layer
// so symbols never overlap. Each cell holds the id of the piece that owns it;
// -1 is reserved HUD. Cost is proportional to the rectangle area, never to the
// number of units or buildings behind a symbol.
const CW = 10, CH = 8;
export function createSpace() {
  const cells = new Map();
  const key = (x, y) => (x + 1024) * 4096 + (y + 1024);
  const range = (x0, y0, x1, y1) => [Math.floor(x0 / CW), Math.floor(y0 / CH), Math.floor((x1 - 1e-6) / CW), Math.floor((y1 - 1e-6) / CH)];
  return {
    clear() { cells.clear(); },
    free(x0, y0, x1, y1) {
      const [a, b, c, d] = range(x0, y0, x1, y1);
      for (let x = a; x <= c; x++) for (let y = b; y <= d; y++) if (cells.has(key(x, y))) return false;
      return true;
    },
    // First piece found inside a rectangle, used to fold a displaced symbol into its neighbour.
    owner(x0, y0, x1, y1) {
      const [a, b, c, d] = range(x0, y0, x1, y1);
      for (let x = a; x <= c; x++) for (let y = b; y <= d; y++) { const id = cells.get(key(x, y)); if (id !== undefined) return id; }
      return undefined;
    },
    take(x0, y0, x1, y1, id) {
      const [a, b, c, d] = range(x0, y0, x1, y1);
      for (let x = a; x <= c; x++) for (let y = b; y <= d; y++) if (!cells.has(key(x, y))) cells.set(key(x, y), id);
    },
    at(x, y) { return cells.get(key(Math.floor(x / CW), Math.floor(y / CH))); },
  };
}


// IntersectionObserver delivers viewport rectangles after layout, including the
// hidden controls that a zoom just revealed. Re-observe at HUD cadence because
// a fully visible panel can move without crossing an intersection threshold.
export function observeHud(initialScene, changed) {
  const selector = '#strategic-cockpit,#cockpit-details,#far-dock,#general-panel,#bottom-panel,#strategic-map-key,#strategic-label,#performance-overlay,#scoreboard';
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
      for (const panel of document.querySelectorAll(selector)) observer.observe(panel);
    },
    scale(width) { return (cssWidth || width) / width; },
    reserve(space) { for (const r of rects) space.take(...r, -1); },
  };
}
