// Fold overlapping items within each lane, then let the shared occupancy
// grid place incompatible kinds. Cards normalize x and y by their dimensions
// so a half-unit radius describes the full rectangle.
// Each pass bins the survivors in a grid of the widest disc, so a pass costs
// O(n) lookups; a symbol that grew meanwhile is caught by the next pass.
const SPAN = 1 << 15;

// items: { x, y, r, lane } in CSS px. `radius(item)` is the drawn radius and
// `merge(host, other)` folds `other` into `host` and moves host to the centroid.
export function declutter(items, radius, merge, boxes = false) {
  let live = items;
  for (;;) {
    for (const item of live) item.r = radius(item);
    live = live.slice().sort((a, b) => b.r - a.r || (b.weight ?? 0) - (a.weight ?? 0) || a.x - b.x || a.y - b.y || a.lane - b.lane);
    let widest = 1;
    for (const item of live) widest = Math.max(widest, item.r);
    const cell = widest * 2;
    const lanes = new Map(), survivors = [];
    const key = (x, y) => (Math.floor(x / cell) + SPAN) * 2 * SPAN + Math.floor(y / cell) + SPAN;
    let merged = false;
    for (const item of live) {
      let buckets = lanes.get(item.lane);
      if (!buckets) { buckets = new Map(); lanes.set(item.lane, buckets); }
      const cx = Math.floor(item.x / cell), cy = Math.floor(item.y / cell);
      let host;
      for (let dx = -1; dx <= 1 && !host; dx++) for (let dy = -1; dy <= 1 && !host; dy++) {
        const bucket = buckets.get((cx + dx + SPAN) * 2 * SPAN + cy + dy + SPAN);
        if (!bucket) continue;
        for (const other of bucket) {
          const reach = other.r + item.r;
          const x = Math.abs(other.x - item.x), y = Math.abs(other.y - item.y);
          if (boxes ? x < reach && y < reach : x * x + y * y < reach * reach) { host = other; break; }
        }
      }
      if (host) {
        const from = key(host.x, host.y);
        merge(host, item);
        host.r = radius(host);
        merged = true;
        const to = key(host.x, host.y);
        if (to !== from) {
          const old = buckets.get(from);
          old.splice(old.indexOf(host), 1);
          let bucket = buckets.get(to);
          if (!bucket) { bucket = []; buckets.set(to, bucket); }
          bucket.push(host);
        }
        continue;
      }
      const at = key(item.x, item.y);
      let bucket = buckets.get(at);
      if (!bucket) { bucket = []; buckets.set(at, bucket); }
      bucket.push(item);
      survivors.push(item);
    }
    live = survivors;
    if (!merged) return live;
  }
}

// Disc radius that grows with the count, so a big group reads as big.
export const grow = (base, count) => base * (1 + .22 * Math.log2(Math.max(1, count)));
