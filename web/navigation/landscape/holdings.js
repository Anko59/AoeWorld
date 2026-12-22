import { actorColour } from '/minimap.js';

// The HUD packs a seat id above the low 24 colour bits of a land run.
export const holdingOwner = key => Math.floor(key / 0x1000000);

// Below this zoom use the continent ownership wash.
export const CONTINENT_ZOOM = 0.003;
// Keep a margin around the viewport so a pan usually costs a blit.
const PAD = 64;
const STRIP = 96;
// Rings of the glow inside a border, [width in px, opacity], widest first.
const GLOW = [[22, .05], [18, .05], [14, .06], [11, .07], [8, .08], [5, .09]];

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

// Every realm is painted in its player colour, the one its units wear.
function paint(context, matrix, realms, zoom, scale, continent) {
  const px = 1 / (57 * zoom * scale);
  context.lineJoin = 'round'; context.lineCap = 'round';
  for (const [colour, realm, seat] of realms) {
    context.save();
    context.setTransform(matrix);
    context.fillStyle = context.strokeStyle = actorColour(colour);
    context.globalAlpha = continent ? .46 : seat?.own ? .09 : seat?.hostile ? .4 : .2;
    context.fill(realm.path, 'evenodd');
    context.save();
    context.clip(realm.path, 'evenodd');
    for (const [width, alpha] of GLOW) {
      context.globalAlpha = alpha; context.lineWidth = 2 * width * px;
      context.stroke(realm.path);
    }
    context.restore();
    context.globalAlpha = .55; context.strokeStyle = '#17110a'; context.lineWidth = 3.4 * px;
    context.stroke(realm.path);
    context.globalAlpha = 1; context.strokeStyle = actorColour(colour); context.lineWidth = 1.8 * px;
    context.stroke(realm.path);
    context.restore();
  }
}

// Build one outline per realm at HUD cadence from authorized row runs. Opposing
// edges of adjacent runs cancel, so it follows the land rather than tile rows.
export function initHoldings() {
  const surface = document.createElement('canvas');
  let cached = null;
  let previous = new Float64Array(), paths = new Map(), count = 0, grid = 1;
  return {
    // `rows` is the side in tiles of the grid the runs lie on: each run is that
    // many rows tall. Land too wide to send exactly arrives on a coarser grid.
    update(values = [], rows = 1) {
      // Keep an owned numeric snapshot: a string signature boxes every value
      // even when the first changed row already tells us to rebuild the paths.
      rows = rows >= 1 ? rows : 1;
      let same = values.length === previous.length && rows === grid;
      for (let i = 0; same && i < values.length; i++) {
        const value = values[i], old = previous[i];
        same = value === old || Number.isNaN(value) && Number.isNaN(old);
      }
      if (same) return false;
      cached = null; grid = rows;
      previous = new Float64Array(values); paths = new Map(); count = 0;
      const edges = new Map(), horizontal = new Map();
      function edge(colour, x0, y0, x1, y1) {
        const a = `${x0},${y0}`, b = `${x1},${y1}`;
        const key = `${colour}:${a < b ? `${a}:${b}` : `${b}:${a}`}`;
        if (edges.has(key)) edges.delete(key);
        else edges.set(key, [colour, x0, y0, x1, y1]);
      }
      for (let i = 0; i + 3 < values.length; i += 4) {
        const [x0, y, x1, colour] = values.slice(i, i + 4);
        if (![x0,y,x1,colour].every(Number.isFinite) || x1 <= x0) continue;
        const path = paths.get(colour) ?? { parts: new Map(), edges: [], path: null, box: [Infinity, Infinity, -Infinity, -Infinity] };
        paths.set(colour, path); count++;
        // The weighted centre of a realm's land places its name, per strip, so
        // a name can follow the part of the realm in view.
        const area = (x1 - x0) * rows, index = Math.floor(y / STRIP);
        let part = path.parts.get(index);
        if (!part) path.parts.set(index, part = { len: 0, sx: 0, sy: 0 });
        part.len += area; part.sx += area * (x0 + x1) / 2; part.sy += area * (y + rows / 2);
        // Isometric bounds: x - y and x + y.
        path.box[0] = Math.min(path.box[0], x0 - y - rows); path.box[2] = Math.max(path.box[2], x1 - y);
        path.box[1] = Math.min(path.box[1], x0 + y); path.box[3] = Math.max(path.box[3], x1 + y + rows);
        for (const [row, sign] of [[y,1],[y+rows,-1]]) {
          const line = horizontal.get(`${colour}:${row}`) ?? { colour, row, events: [] };
          line.events.push([x0,sign],[x1,-sign]); horizontal.set(`${colour}:${row}`,line);
        }
        edge(colour,x0,y,x0,y+rows); edge(colour,x1,y,x1,y+rows);
      }
      for (const { colour, row, events } of horizontal.values()) {
        events.sort((a,b) => a[0]-b[0]);
        let balance = 0, previous = 0;
        for (const [x, delta] of events) {
          if (balance !== 0 && x > previous) paths.get(colour).edges.push([previous,row,x,row]);
          balance += delta; previous = x;
        }
      }
      for (const [colour, ...line] of edges.values()) paths.get(colour).edges.push(line);
      for (const realm of paths.values()) {
        realm.path = new Path2D();
        for (const loop of chainLoops(realm.edges)) traceLoop(realm.path, loop, 2 * rows);
        realm.edges = null;
      }
      return true;
    },
    draw(context, plane, zoom, enabled, level = 1, scale = 1, land) {
      if (!enabled || !count) return 0;
      plane();
      const matrix = context.getTransform(), continent = level === 2 && zoom < CONTINENT_ZOOM;
      const w = context.canvas.width + 2 * PAD, h = context.canvas.height + 2 * PAD;
      if (!cached || surface.width !== w || surface.height !== h
        || cached.land !== land || cached.scale !== scale || cached.zoom !== zoom || cached.continent !== continent
        || Math.abs(matrix.e - cached.x) > PAD || Math.abs(matrix.f - cached.y) > PAD) {
        if (surface.width !== w || surface.height !== h) { surface.width = w; surface.height = h; }
        const layer = surface.getContext('2d');
        layer.resetTransform(); layer.clearRect(0, 0, w, h);
        cached = { x: matrix.e, y: matrix.f, scale, zoom, continent, land };
        const shifted = DOMMatrix.fromMatrix(matrix);
        shifted.e += PAD; shifted.f += PAD;
        const margin = 32 / scale;
        const visible = [];
        for (const [colour, realm] of paths) {
          const [left, top, right, bottom] = realm.box;
          if (shifted.e + right * shifted.a >= -margin && shifted.e + left * shifted.a <= w + margin
            && shifted.f + bottom * shifted.b >= -margin && shifted.f + top * shifted.b <= h + margin) {
            visible.push([colour, realm, land?.get(holdingOwner(colour))]);
          }
        }
        paint(layer, shifted, visible, zoom, scale, continent);
      }
      context.resetTransform();
      context.drawImage(surface, matrix.e - cached.x - PAD, matrix.f - cached.y - PAD);
      context.globalCompositeOperation = 'source-over';
      return count;
    },
    // Each realm in view is named on its land, the strongest first so they win
    // the space and are set larger. A name needs land to stand on: it appears
    // once the realm's visible area can hold it, so zooming out names the
    // bigger realms and zooming in names every one. `who(colour)` gives
    // { name, share (0..1 of the strongest realm), star }.
    labels(context, project, scale, zoom, space, who) {
      const u = 1 / scale, width = context.canvas.width, height = context.canvas.height;
      const realms = [];
      for (const [colour, path] of paths) {
        // The part of the realm in view: its strips whose centre is on screen.
        let len = 0, sx = 0, sy = 0;
        for (const part of path.parts.values()) {
          if (!part.len) continue;
          const [x, y] = project([part.sx / part.len, part.sy / part.len]);
          if (x < 0 || y < 0 || x >= width || y >= height) continue;
          len += part.len; sx += part.sx; sy += part.sy;
        }
        const realm = len && who(colour);
        if (realm?.name) realms.push({ ...realm, len, at: [sx / len, sy / len] });
      }
      realms.sort((a, b) => b.share - a.share || b.len - a.len);
      context.textAlign = 'center'; context.textBaseline = 'middle';
      let drawn = 0;
      for (const { name, share, star, len, at } of realms) {
        const text = `${star ? '★ ' : ''}${name.toUpperCase()}`;
        const font = 11 + 9 * Math.sqrt(share);
        context.font = `bold ${font * u}px Georgia,serif`;
        const wide = context.measureText(text).width * scale;
        // Area on screen: 4096 x zoom² px² per tile on the isometric plane.
        if (wide > Math.sqrt(len * 4096 * zoom * zoom) * 1.6) continue;
        const [x, y] = project(at);
        const half = wide / 2 + 5, tall = font * 1.4 / 2;
        const shift = [0, -28, 28, -56, 56].find(dy => {
          const top = y * scale + dy - tall;
          return top >= 0 && top + 2 * tall <= height * scale
            && x * scale >= half && x * scale + half <= width * scale
            && space.free(x * scale - half, top, x * scale + half, top + 2 * tall);
        });
        if (shift === undefined) continue;
        const cy = y + shift * u;
        space.take(x * scale - half, cy * scale - tall, x * scale + half, cy * scale + tall, -3);
        context.strokeStyle = 'rgba(20,12,6,.85)'; context.lineWidth = 3.5 * u;
        context.lineJoin = 'round'; context.strokeText(text, x, cy + .5 * u);
        context.fillStyle = star ? '#ffe28a' : '#fff6dc'; context.fillText(text, x, cy + .5 * u);
        drawn++;
      }
      return drawn;
    },
    reset() { cached = null; surface.width = 0; previous = new Float64Array(); paths.clear(); count = 0; grid = 1; },
  };
}
