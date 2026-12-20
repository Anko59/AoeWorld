// Walking domains as areas. The client holds a domain as unordered boundary
// segments in tiles; they are chained into closed loops once, when the zone
// arrives, and every frame only maps the retained path onto the screen.

const key = (x, y) => x * 262144 + y;

// Chain axis-aligned segments [x0, y0, x1, y1, ...] into closed point loops.
export function chainLoops(edges) {
  const n = Math.floor(edges.length / 4);
  const ends = new Map();
  const add = (k, i) => { const list = ends.get(k); if (list) list.push(i); else ends.set(k, [i]); };
  for (let i = 0; i < n; i++) {
    add(key(edges[4 * i], edges[4 * i + 1]), i);
    add(key(edges[4 * i + 2], edges[4 * i + 3]), i);
  }
  const used = new Uint8Array(n), loops = [];
  for (let i = 0; i < n; i++) {
    if (used[i]) continue;
    used[i] = 1;
    const start = key(edges[4 * i], edges[4 * i + 1]);
    const points = [edges[4 * i], edges[4 * i + 1], edges[4 * i + 2], edges[4 * i + 3]];
    let at = key(points[2], points[3]);
    while (at !== start) {
      const j = ends.get(at)?.find(s => !used[s]);
      if (j === undefined) break;
      used[j] = 1;
      const forward = key(edges[4 * j], edges[4 * j + 1]) === at;
      points.push(edges[4 * j + (forward ? 2 : 0)], edges[4 * j + (forward ? 3 : 1)]);
      at = key(points[points.length - 2], points[points.length - 1]);
    }
    loops.push(points);
  }
  return loops;
}

// Area (tiles squared) enclosed by loops: outer rings minus holes, any winding.
const shoelace = p => {
  let area = 0;
  for (let i = 0; i + 2 < p.length; i += 2) area += p[i] * p[i + 3] - p[i + 2] * p[i + 1];
  return Math.abs(area) / 2;
};
const contains = (p, x, y) => {
  let inside = false;
  for (let i = 0, j = p.length - 2; i < p.length; j = i, i += 2) {
    if ((p[i + 1] > y) !== (p[j + 1] > y) && x < (p[j] - p[i]) * (y - p[i + 1]) / (p[j + 1] - p[i + 1]) + p[i]) inside = !inside;
  }
  return inside;
};
// A loop nested inside an odd number of others is a hole (even-odd, as filled).
export function loopArea(loops) {
  let sum = 0;
  loops.forEach((p, i) => {
    // Probe a point just inside the first edge's midpoint, off the boundary.
    const x = (p[0] + p[2]) / 2 + .01, y = (p[1] + p[3]) / 2 + .01;
    const depth = loops.filter((q, j) => j !== i && contains(q, x, y)).length;
    sum += (depth % 2 ? -1 : 1) * shoelace(p);
  });
  return sum;
}

// The reach ring is this many times the domain's equivalent radius.
export const REACH = 1.5;
export const equivalentRadius = area => Math.sqrt(area / Math.PI);

export const FILL = 'rgba(226,184,74,.28)';
export const EDGE = '#e2b84a';
export const REACH_COLOUR = 'rgba(226,184,74,.55)';
const REACH_DASH = [3, 4];
const NO_DASH = [];

export function createDomains() {
  const zones = new Map();
  const unitAt = new Map();
  const matrix = new DOMMatrix();
  return {
    get count() { return zones.size; },
    zone(id, vassal, edges) {
      if (!edges.length) { zones.delete(id); return; }
      const loops = chainLoops(edges);
      const path = new Path2D();
      let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
      for (const p of loops) {
        path.moveTo(p[0], p[1]);
        for (let i = 0; i < p.length; i += 2) {
          if (i) path.lineTo(p[i], p[i + 1]);
          x0 = Math.min(x0, p[i]); x1 = Math.max(x1, p[i]);
          y0 = Math.min(y0, p[i + 1]); y1 = Math.max(y1, p[i + 1]);
        }
        path.closePath();
      }
      zones.set(id, { vassal, path, area: loopArea(loops), box: [x0, y0, x1, y1] });
    },
    // Seat centres by unit id, so a Steward's zone knows where its ring is centred.
    seats(rows) {
      unitAt.clear();
      for (const r of rows) unitAt.set(r.unit, [r.x, r.y]);
    },
    reset() { zones.clear(); unitAt.clear(); },
    // Steward domains are filled areas with a gold edge and a dashed reach ring;
    // a Vassal's walking area stays a thin outline. Drawn in screen space so the
    // edge keeps its width in every direction of the isometric plane.
    draw(context, [cx, cy, width, height, zoom], u, project) {
      if (!zones.size) return 0;
      const a = 64 * zoom, b = 32 * zoom;
      matrix.a = a; matrix.b = b; matrix.c = -a; matrix.d = b;
      matrix.e = width / 2 - (cx - cy) * a; matrix.f = height / 2 - (cx + cy) * b;
      const steward = new Path2D(), vassal = new Path2D(), rings = [];
      let shown = 0;
      for (const [id, zone] of zones) {
        const [x0, y0, x1, y1] = zone.box;
        // Screen bounds of the tile box from its four corners.
        const left = matrix.e + a * (x0 - y1), right = matrix.e + a * (x1 - y0);
        const top = matrix.f + b * (x0 + y0), bottom = matrix.f + b * (x1 + y1);
        if (right < -50 || bottom < -50 || left > width + 50 || top > height + 50) continue;
        (zone.vassal ? vassal : steward).addPath(zone.path, matrix);
        const seat = !zone.vassal && unitAt.get(id);
        if (seat) rings.push([...project(seat), REACH * equivalentRadius(zone.area)]);
        shown++;
      }
      context.save();
      context.setTransform(1, 0, 0, 1, 0, 0);
      context.fillStyle = FILL; context.fill(steward, 'evenodd');
      context.strokeStyle = EDGE; context.lineWidth = 2.5 * u; context.lineJoin = 'round';
      context.stroke(steward);
      context.globalAlpha = .32; context.strokeStyle = '#df9dff'; context.lineWidth = u;
      context.stroke(vassal);
      context.globalAlpha = 1;
      context.strokeStyle = REACH_COLOUR; context.lineWidth = 1.5 * u;
      context.setLineDash(REACH_DASH.map(n => n * u));
      for (const [x, y, radius] of rings) {
        context.beginPath();
        // A circle of the plane projects to an axis-aligned ellipse.
        context.ellipse(x, y, a * Math.SQRT2 * radius, b * Math.SQRT2 * radius, 0, 0, Math.PI * 2);
        context.stroke();
      }
      context.setLineDash(NO_DASH);
      context.restore();
      return shown;
    },
  };
}
