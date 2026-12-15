import { actorColour } from '/minimap.js';

// Below this zoom the whole continent is in view: realms become solid areas.
export const CONTINENT_ZOOM = 0.003;
// Keep a small margin around the viewport so a pan usually costs a blit.
// The blurred border is clipped by the authorised fill. Using the borders
// (not the union's silhouette) also lights the seam between two owners.
const PAD = 64, DOWN = 4;
const STRIP = 96;
function strip(path, y) {
  const index = Math.floor(y / STRIP);
  let part = path.parts.get(index);
  if (!part) {
    part = { fill: new Path2D(), border: new Path2D(), left: Infinity, right: -Infinity,
      top: Infinity, bottom: -Infinity };
    path.parts.set(index, part);
  }
  return part;
}
function extend(piece, x0, x1, y) {
  piece.left = Math.min(piece.left, x0 - y - 1); piece.right = Math.max(piece.right, x1 - y);
  piece.top = Math.min(piece.top, x0 + y); piece.bottom = Math.max(piece.bottom, x1 + y + 1);
}
function paint(context, matrix, paths, zoom, scale, solid, scratch) {
  const px = 1 / (57 * zoom * scale);
  context.setTransform(matrix);
  context.lineJoin = 'round';
  for (const [colour, path] of paths) {
    context.fillStyle = actorColour(colour);
    context.fill(path.fill);
  }
  if (!solid && !('filter' in context)) {
    context.save(); context.resetTransform(); context.globalCompositeOperation = 'destination-in';
    context.fillStyle = 'rgba(0,0,0,.14)'; context.fillRect(0, 0, context.canvas.width, context.canvas.height); context.restore();
  } else if (!solid) {
    const w = Math.ceil(context.canvas.width / DOWN), h = Math.ceil(context.canvas.height / DOWN);
    if (scratch.width !== w || scratch.height !== h) { scratch.width = w; scratch.height = h; }
    const mask = scratch.getContext('2d');
    mask.resetTransform(); mask.clearRect(0, 0, w, h);
    mask.setTransform(matrix.a / DOWN, matrix.b / DOWN, matrix.c / DOWN, matrix.d / DOWN,
      matrix.e / DOWN, matrix.f / DOWN);
    mask.lineWidth = 18 * px;
    mask.lineCap = 'round';
    for (const [colour, path] of paths) {
      mask.strokeStyle = actorColour(colour);
      mask.stroke(path.border);
    }
    context.save();
    context.resetTransform();
    // Keep the fill colour, modulate its alpha with the softened border.
    mask.resetTransform();
    mask.filter = `blur(${7 / scale / DOWN}px)`;
    mask.globalCompositeOperation = 'copy';
    mask.drawImage(scratch, 0, 0);
    mask.filter = 'none';
    mask.globalCompositeOperation = 'source-over';
    mask.fillStyle = 'rgba(0,0,0,.09)';
    mask.fillRect(0, 0, w, h);
    context.globalCompositeOperation = 'destination-in';
    context.drawImage(scratch, 0, 0, w * DOWN, h * DOWN);
    context.restore();
  }
  context.lineWidth = (solid ? 1.2 : 1.8) * px;
  for (const [colour, path] of paths) {
    context.strokeStyle = solid ? 'rgba(18,10,6,.7)' : 'rgba(255,248,220,.72)';
    context.stroke(path.border);
    if (!solid) {
      context.strokeStyle = actorColour(colour);
      context.globalAlpha = .4; context.stroke(path.border); context.globalAlpha = 1;
    }
  }
}

// Build paths at HUD cadence from authorized row runs. Opposing edges of
// adjacent runs cancel, so the stroke follows holdings rather than tile rows.
export function initHoldings() {
  const surface = document.createElement('canvas'), scratch = document.createElement('canvas');
  let cached = null;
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
      cached = null;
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
        const path = paths.get(colour) ?? { parts: new Map(), len: 0, sx: 0, sy: 0 };
        // Include the lower edge in the next strip's bounds when it lies
        // exactly on a strip boundary. Shared edges cancel before partitioning.
        const piece = strip(path, y);
        extend(piece, x0, x1, y);
        const lower = strip(path, y + 1);
        if (lower !== piece) extend(lower, x0, x1, y);
        piece.fill.rect(x0, y, x1-x0, 1); paths.set(colour, path); count++;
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
        const border = strip(paths.get(colour), row).border;
        let balance = 0, previous = 0;
        for (const [x, delta] of events) {
          if (balance !== 0 && x > previous) { border.moveTo(previous,row); border.lineTo(x,row); }
          balance += delta; previous = x;
        }
      }
      for (const [colour,x0,y0,x1,y1] of edges.values()) {
        const border = strip(paths.get(colour), y0).border;
        border.moveTo(x0,y0); border.lineTo(x1,y1);
      }
      return true;
    },
    draw(context, plane, zoom, enabled, level = 1, scale = 1) {
      if (!enabled || !count) return 0;
      plane();
      const matrix = context.getTransform(), solid = level === 2 && zoom < CONTINENT_ZOOM;
      const w = context.canvas.width + 2 * PAD, h = context.canvas.height + 2 * PAD;
      if (!cached || surface.width !== w || surface.height !== h
        || cached.scale !== scale || cached.zoom !== zoom || cached.solid !== solid
        || Math.abs(matrix.e - cached.x) > PAD || Math.abs(matrix.f - cached.y) > PAD) {
        if (surface.width !== w || surface.height !== h) { surface.width = w; surface.height = h; }
        const layer = surface.getContext('2d');
        layer.resetTransform(); layer.clearRect(0, 0, w, h);
        cached = { x: matrix.e, y: matrix.f, scale, zoom, solid };
        const shifted = DOMMatrix.fromMatrix(matrix);
        shifted.e += PAD; shifted.f += PAD;
        const margin = 32 / scale;
        const visible = [];
        for (const [colour, path] of paths) for (const p of path.parts.values()) {
          if (shifted.e + p.right * shifted.a >= -margin && shifted.e + p.left * shifted.a <= w + margin
            && shifted.f + p.bottom * shifted.b >= -margin && shifted.f + p.top * shifted.b <= h + margin) {
            visible.push([colour, p]);
          }
        }
        paint(layer, shifted, visible, zoom, scale, solid, scratch);
      }
      context.resetTransform();
      if (solid) context.globalCompositeOperation = 'multiply';
      context.drawImage(surface, matrix.e - cached.x - PAD, matrix.f - cached.y - PAD);
      context.globalCompositeOperation = 'source-over';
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
        const shift = [0, -28, 28, -56, 56].find(dy => {
          const top = y * scale + dy - 9;
          return top >= 0 && top + 18 <= context.canvas.height * scale
            && x * scale >= half && x * scale + half <= context.canvas.width * scale
            && space.free(x * scale - half, top, x * scale + half, top + 18);
        });
        if (shift === undefined) continue;
        const cy = y + shift * u;
        space.take(x * scale - half, cy * scale - 9, x * scale + half, cy * scale + 9, -3);
        context.fillStyle = 'rgba(20,12,6,.8)';
        context.beginPath(); context.roundRect(x - half * u, cy - 9 * u, 2 * half * u, 18 * u, 3 * u); context.fill();
        context.fillStyle = '#fff6dc'; context.fillText(name, x, cy + .5 * u);
        drawn++;
      }
      return drawn;
    },
    reset() { cached = null; surface.width = scratch.width = 0; previous = new Float64Array(); paths.clear(); count = 0; },
  };
}
