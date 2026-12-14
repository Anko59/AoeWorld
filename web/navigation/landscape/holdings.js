import { actorColour } from '/minimap.js';

// Below this zoom the whole continent is in view: realms become solid areas.
export const CONTINENT_ZOOM = 0.003;
// Inner glow of a holding: its mask minus the blurred mask leaves an alpha of
// 1 - blur inside the area, about .5 at the border and fading over 14 screen px.
// Drawn at a quarter of the resolution, so the cost follows the pixels, not the paths.
const GLOW_DOWN = 4, GLOW_BLUR = 8, GLOW_PAD = 8; // the pad keeps the screen edge from glowing
let mask = null, rim = null;
function glow(context, matrix, paths, scale) {
  if (!('filter' in context)) return;
  const w = Math.ceil(context.canvas.width / GLOW_DOWN) + 2 * GLOW_PAD, h = Math.ceil(context.canvas.height / GLOW_DOWN) + 2 * GLOW_PAD;
  mask ??= document.createElement('canvas'); rim ??= document.createElement('canvas');
  for (const canvas of [mask, rim]) if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
  const m = mask.getContext('2d'), r = rim.getContext('2d');
  if (!m || !r) return;
  m.setTransform(1, 0, 0, 1, 0, 0); m.clearRect(0, 0, w, h);
  m.setTransform(matrix.a / GLOW_DOWN, matrix.b / GLOW_DOWN, matrix.c / GLOW_DOWN, matrix.d / GLOW_DOWN,
    matrix.e / GLOW_DOWN + GLOW_PAD, matrix.f / GLOW_DOWN + GLOW_PAD);
  for (const [colour, path] of paths) { m.fillStyle = actorColour(colour); m.fill(path.fill); }
  r.setTransform(1, 0, 0, 1, 0, 0); r.globalCompositeOperation = 'source-over'; r.filter = 'none';
  r.clearRect(0, 0, w, h); r.drawImage(mask, 0, 0);
  r.globalCompositeOperation = 'destination-out';
  r.filter = `blur(${GLOW_BLUR / scale / GLOW_DOWN}px)`; r.drawImage(mask, 0, 0);
  r.filter = 'none'; r.globalCompositeOperation = 'source-over';
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.imageSmoothingEnabled = true;
  context.drawImage(rim, -GLOW_PAD * GLOW_DOWN, -GLOW_PAD * GLOW_DOWN, w * GLOW_DOWN, h * GLOW_DOWN);
}

// Build paths at HUD cadence from authorized row runs. Opposing edges of
// adjacent runs cancel, so the stroke follows holdings rather than tile rows.
export function initHoldings() {
  let previous = new Float64Array(), paths = new Map(), count = 0;
  return {
    has() { return count > 0; },
    update(values = []) {
      // Keep an owned numeric snapshot: a string signature boxes every value
      // even when the first changed row already tells us to rebuild the paths.
      let same = values.length === previous.length;
      for (let i = 0; same && i < values.length; i++) {
        const value = values[i], old = previous[i];
        same = value === old || Number.isNaN(value) && Number.isNaN(old);
      }
      if (same) return false;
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
        const path = paths.get(colour) ?? { fill: new Path2D(), border: new Path2D(), len: 0, sx: 0, sy: 0 };
        path.fill.rect(x0, y, x1-x0, 1); paths.set(colour, path); count++;
        // The weighted centre of a realm's rows places its name.
        path.len += x1 - x0; path.sx += (x1 - x0) * (x0 + x1) / 2; path.sy += (x1 - x0) * (y + .5);
        for (const [row, sign] of [[y,1],[y+1,-1]]) {
          const key = `${colour}:${row}`;
          const line = horizontal.get(key) ?? { colour, row, events: [] };
          line.events.push([x0,sign],[x1,-sign]); horizontal.set(key,line);
        }
        edge(colour,x0,y,x0,y+1); edge(colour,x1,y,x1,y+1);
      }
      for (const { colour, row, events } of horizontal.values()) {
        events.sort((a,b) => a[0]-b[0]);
        const border = paths.get(colour).border;
        let balance = 0, previous = 0;
        for (const [x, delta] of events) {
          if (balance !== 0 && x > previous) { border.moveTo(previous,row); border.lineTo(x,row); }
          balance += delta; previous = x;
        }
      }
      for (const [colour,x0,y0,x1,y1] of edges.values()) {
        const border = paths.get(colour).border;
        border.moveTo(x0,y0); border.lineTo(x1,y1);
      }
      return true;
    },
    // Map zoom: a faint fill, a light edge and an inner glow that fades over 14
    // screen px; below continent zoom the realms are solid areas that keep the
    // relief of the (greyed) ground under them. Markers zoom keeps the thin outline.
    draw(context, plane, zoom, enabled, level = 1, scale = 1) {
      if (!enabled) return 0;
      if (level === 2) {
        plane();
        // World width of one screen pixel across a tile edge on the isometric plane.
        const px = 1 / (57 * zoom);
        context.lineJoin = 'round';
        if (zoom < CONTINENT_ZOOM) {
          // The grey ground is light, so multiplying keeps its relief under the colour.
          context.globalCompositeOperation = 'multiply';
          for (const [colour, path] of paths) { context.fillStyle = actorColour(colour); context.fill(path.fill); }
          context.globalCompositeOperation = 'source-over';
          context.lineWidth = 1.2 * px; context.strokeStyle = 'rgba(18,10,6,.7)';
          for (const path of paths.values()) context.stroke(path.border);
          return count;
        }
        glow(context, context.getTransform(), paths, scale);
        plane();
        context.globalAlpha = .05;
        for (const [colour, path] of paths) { context.fillStyle = actorColour(colour); context.fill(path.fill); }
        context.globalAlpha = 1;
        context.lineWidth = 1.6 * px;
        for (const [colour, path] of paths) {
          context.strokeStyle = 'rgb(255,248,220)'; context.globalAlpha = .55; context.stroke(path.border);
          context.strokeStyle = actorColour(colour); context.globalAlpha = .35; context.stroke(path.border);
        }
        context.globalAlpha = 1;
        return count;
      }
      plane(); context.lineWidth = 1.5/(64*zoom);
      for (const [colour, path] of paths) {
        context.fillStyle = context.strokeStyle = actorColour(colour);
        context.globalAlpha = .14; context.fill(path.fill);
        context.globalAlpha = .9; context.stroke(path.border);
      }
      context.globalAlpha = 1;
      return count;
    },
    // Realm names on dark plates at continent zoom, for realms big enough to hold one.
    labels(context, project, scale, zoom, space, nameOf) {
      const u = 1 / scale;
      context.font = `bold ${11 * u}px Georgia,serif`;
      context.textAlign = 'center'; context.textBaseline = 'middle';
      let drawn = 0;
      for (const [colour, path] of [...paths].sort((a, b) => b[1].len - a[1].len)) {
        const name = nameOf(colour);
        // Area on screen: 4096 x zoom² px² per tile on the isometric plane.
        if (!name || path.len * 4096 * zoom * zoom < 400) continue;
        const [x, y] = project([path.sx / path.len, path.sy / path.len]);
        const half = context.measureText(name).width / 2 * scale + 5;
        const rect = [x * scale - half, y * scale - 9, x * scale + half, y * scale + 9];
        if (!space.free(...rect)) continue;
        space.take(...rect, -3);
        context.fillStyle = 'rgba(20,12,6,.8)';
        context.beginPath(); context.roundRect(x - half * u, y - 9 * u, 2 * half * u, 18 * u, 3 * u); context.fill();
        context.fillStyle = '#fff6dc'; context.fillText(name, x, y + .5 * u);
        drawn++;
      }
      return drawn;
    },
    reset() { previous = new Float64Array(); paths.clear(); count = 0; },
  };
}
