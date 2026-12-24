// Outlines of land: closed loops around row runs, and the part of a loop that
// matters to one rectangle of the screen.
const key = (x, y) => x * 262144 + y;
// Chain axis-aligned segments [x0, y0, x1, y1] into closed corner loops.
export function chainLoops(edges) {
  const ends = new Map(), used = new Uint8Array(edges.length), loops = [];
  const add = (k, i) => { const list = ends.get(k); if (list) list.push(i); else ends.set(k, [i]); };
  edges.forEach(([x0, y0, x1, y1], i) => { add(key(x0, y0), i); add(key(x1, y1), i); });
  edges.forEach((edge, first) => {
    if (used[first]) return;
    used[first] = 1;
    const start = key(edge[0], edge[1]), points = [[edge[0], edge[1]], [edge[2], edge[3]]];
    for (let at = key(edge[2], edge[3]); at !== start;) {
      const next = ends.get(at).find(i => !used[i]);
      if (next === undefined) break;
      used[next] = 1;
      const [x0, y0, x1, y1] = edges[next], [px, py] = points.at(-1), prior = points.at(-2);
      const to = key(x0, y0) === at ? [x1, y1] : [x0, y0];
      // Straight on: move the last corner instead of adding one.
      if ((prior[0] === px && px === to[0]) || (prior[1] === py && py === to[1])) points.pop();
      points.push(to);
      at = key(to[0], to[1]);
    }
    loops.push(points);
  });
  return loops;
}

// Trace a loop with its corners cut `cut` tiles from the tip, or halfway along
// a shorter side: a staircase of grid steps becomes one slanted line.
export function traceLoop(path, points, cut) {
  let started = false;
  for (let i = 0; i + 1 < points.length; i++) {
    const [x0, y0] = points[i], [x1, y1] = points[i + 1];
    const length = Math.abs(x1 - x0) + Math.abs(y1 - y0), t = Math.min(.5, cut / length);
    for (const at of t < .5 ? [t, 1 - t] : [.5]) {
      const x = x0 + (x1 - x0) * at, y = y0 + (y1 - y0) * at;
      if (started) path.lineTo(x, y); else path.moveTo(x, y);
      started = true;
    }
  }
  path.closePath();
}

// The outline of runs [x0, y, x1, ...] that are `rows` tall, as flat loops of
// x, y. Opposing edges of adjacent runs cancel, so it follows the land rather
// than tile rows.
export function outline(runs, rows) {
  const sides = new Map(), horizontal = new Map(), edges = [];
  const side = (x, y) => { const at = key(x, y); if (!sides.delete(at)) sides.set(at, [x, y, x, y + rows]); };
  const line = (y, x0, x1, sign) => {
    const events = horizontal.get(y);
    if (events) events.push([x0, sign], [x1, -sign]); else horizontal.set(y, [[x0, sign], [x1, -sign]]);
  };
  for (let i = 0; i < runs.length; i += 3) {
    const x0 = runs[i], y = runs[i + 1], x1 = runs[i + 2];
    line(y, x0, x1, 1); line(y + rows, x0, x1, -1);
    side(x0, y); side(x1, y);
  }
  for (const [row, events] of horizontal) {
    events.sort((a, b) => a[0] - b[0]);
    let balance = 0, previous = 0;
    for (const [x, delta] of events) {
      if (balance !== 0 && x > previous) edges.push([previous, row, x, row]);
      balance += delta; previous = x;
    }
  }
  edges.push(...sides.values());
  return chainLoops(edges).map(loop => {
    const flat = [], add = (x, y) => { flat.push(x, y); };
    traceLoop({ moveTo: add, lineTo: add, closePath() {} }, loop, 2 * rows);
    return Float64Array.from(flat);
  });
}

// The loop without the points closer than `tolerance` tiles to the last kept
// one, so no part of it moves further than that.
export function thin(loop, tolerance) {
  const kept = [loop[0], loop[1]], limit = tolerance * tolerance;
  let x = loop[0], y = loop[1];
  for (let i = 2; i < loop.length; i += 2) {
    const dx = loop[i] - x, dy = loop[i + 1] - y;
    if (dx * dx + dy * dy < limit) continue;
    kept.push(x = loop[i], y = loop[i + 1]);
  }
  // Land smaller than the tolerance stays, as a dot of border.
  if (kept.length < 4) kept.push(kept[0], kept[1]);
  return Float64Array.from(kept);
}

let clipped = new Float64Array(1024), spare = new Float64Array(1024);
// Adds the loop to `path`, cut to the half planes a x + b y + c >= 0 around a
// rectangle: what is drawn inside the rectangle stays the same.
export function addClipped(path, loop, planes) {
  let from = loop, count = loop.length;
  for (const [a, b, c] of planes) {
    let outside = false;
    for (let i = 0; i < count; i += 2) if (a * from[i] + b * from[i + 1] + c < 0) { outside = true; break; }
    if (!outside) continue;
    if (spare.length < 2 * count + 4) spare = new Float64Array(4 * count + 4);
    let n = 0, px = from[count - 2], py = from[count - 1], was = a * px + b * py + c;
    for (let i = 0; i < count; i += 2) {
      const x = from[i], y = from[i + 1], is = a * x + b * y + c;
      if ((is < 0) !== (was < 0)) {
        const t = was / (was - is);
        spare[n++] = px + (x - px) * t; spare[n++] = py + (y - py) * t;
      }
      if (is >= 0) { spare[n++] = x; spare[n++] = y; }
      px = x; py = y; was = is;
    }
    if (!n) return 0;
    [clipped, spare] = [spare, clipped];
    from = clipped; count = n;
  }
  path.moveTo(from[0], from[1]);
  for (let i = 2; i < count; i += 2) path.lineTo(from[i], from[i + 1]);
  path.closePath();
  return count / 2;
}
