import { actorColour } from '/minimap.js';

// The HUD packs a seat id above the low 24 colour bits of a land run.
export const holdingOwner = key => Math.floor(key / 0x1000000);

// Below this zoom use the continent ownership wash.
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
    part = { fill: new Path2D(), border: new Path2D(), len: 0, sx: 0, sy: 0, left: Infinity, right: -Infinity,
      top: Infinity, bottom: -Infinity };
    path.parts.set(index, part);
  }
  return part;
}
function extend(piece, x0, x1, y, rows) {
  piece.left = Math.min(piece.left, x0 - y - rows); piece.right = Math.max(piece.right, x1 - y);
  piece.top = Math.min(piece.top, x0 + y); piece.bottom = Math.max(piece.bottom, x1 + y + rows);
}
function paint(context, matrix, paths, zoom, scale, continent, scratch) {
  const px = 1 / (57 * zoom * scale);
  context.setTransform(matrix);
  context.lineJoin = 'round';
  for (const [colour, path, seat] of paths) {
    context.globalAlpha = seat?.own ? .24 : 1;
    context.fillStyle = seat?.tint ?? actorColour(colour);
    context.fill(path.fill);
  }
  context.globalAlpha = 1;
  if (!('filter' in context)) {
    context.save(); context.resetTransform(); context.globalCompositeOperation = 'destination-in';
    context.fillStyle = 'rgba(0,0,0,.14)'; context.fillRect(0, 0, context.canvas.width, context.canvas.height); context.restore();
  } else {
    const w = Math.ceil(context.canvas.width / DOWN), h = Math.ceil(context.canvas.height / DOWN);
    if (scratch.width !== w || scratch.height !== h) { scratch.width = w; scratch.height = h; }
    const mask = scratch.getContext('2d');
    mask.resetTransform(); mask.clearRect(0, 0, w, h);
    mask.setTransform(matrix.a / DOWN, matrix.b / DOWN, matrix.c / DOWN, matrix.d / DOWN,
      matrix.e / DOWN, matrix.f / DOWN);
    mask.lineWidth = (continent ? 24 : 15) * px;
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
    mask.fillStyle = continent ? 'rgba(0,0,0,.38)' : 'rgba(0,0,0,.09)';
    mask.fillRect(0, 0, w, h);
    context.globalCompositeOperation = 'destination-in';
    context.globalAlpha = .76;
    context.drawImage(scratch, 0, 0, w * DOWN, h * DOWN);
    context.restore();
  }
  // Feather the outside of the clipped colour without a hard tile stroke.
  context.resetTransform();
  context.filter = `blur(${5 / scale}px)`;
  context.globalCompositeOperation = 'copy';
  context.drawImage(context.canvas, 0, 0);
  context.filter = 'none';
  context.globalCompositeOperation = 'source-over';
  // Once a tile projects to less than a pixel, an inward stroke can vanish
  // entirely. Centre the rim on those edges, still underneath the fog mask.
  const subpixel = 64 * zoom * scale < 1;
  context.setTransform(matrix);
  for (const [colour, path, seat] of paths) {
    if (!seat || seat.own) continue;
    context.save();
    if (!subpixel) context.clip(path.fill);
    context.lineCap = 'round';
    context.fillStyle = seat.tint ?? actorColour(colour);
    context.globalAlpha = subpixel ? (seat.hostile ? .85 : .65) : seat.hostile ? .44 : .28;
    context.fill(path.fill);
    context.globalAlpha = .95;
    context.lineWidth = (subpixel ? (seat.hostile ? 13 : 6) : seat.hostile ? 7 : 3) * px;
    context.strokeStyle = context.fillStyle;
    context.stroke(path.border);
    if (seat.hostile) {
      if (subpixel) {
        context.strokeStyle = '#ff4029';
        context.lineWidth = 8 * px;
        context.stroke(path.border);
      }
      context.strokeStyle = '#ffe1ae';
      context.lineWidth = 2 * px;
      context.stroke(path.border);
    }
    context.restore();
  }
  context.resetTransform();
}

// Build paths at HUD cadence from authorized row runs. Opposing edges of
// adjacent runs cancel, so the stroke follows holdings rather than tile rows.
export function initHoldings() {
  const surface = document.createElement('canvas'), scratch = document.createElement('canvas');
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
        const path = paths.get(colour) ?? { parts: new Map(), len: 0, sx: 0, sy: 0 };
        // Include the lower edge in the next strip's bounds when it lies
        // exactly on a strip boundary. Shared edges cancel before partitioning.
        const piece = strip(path, y);
        extend(piece, x0, x1, y, rows);
        const lower = strip(path, y + rows);
        if (lower !== piece) extend(lower, x0, x1, y, rows);
        piece.fill.rect(x0, y, x1-x0, rows); paths.set(colour, path); count++;
        // The weighted centre of a realm's land places its name, per strip
        // as well, so a name can follow the part of the realm in view.
        const area = (x1 - x0) * rows, cx = (x0 + x1) / 2, cy = y + rows / 2;
        path.len += area; path.sx += area * cx; path.sy += area * cy;
        piece.len += area; piece.sx += area * cx; piece.sy += area * cy;
        for (const [row, sign] of [[y,1],[y+rows,-1]]) {
          const key = `${colour}:${row}`;
          const line = horizontal.get(key) ?? { colour, row, events: [] };
          line.events.push([x0,sign],[x1,-sign]); horizontal.set(key,line);
        }
        edge(colour,x0,y,x0,y+rows); edge(colour,x1,y,x1,y+rows);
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
        for (const [colour, path] of paths) for (const p of path.parts.values()) {
          if (shifted.e + p.right * shifted.a >= -margin && shifted.e + p.left * shifted.a <= w + margin
            && shifted.f + p.bottom * shifted.b >= -margin && shifted.f + p.top * shifted.b <= h + margin) {
            visible.push([colour, p, land?.get(holdingOwner(colour))]);
          }
        }
        paint(layer, shifted, visible, zoom, scale, continent, scratch);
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
    reset() { cached = null; surface.width = scratch.width = 0; previous = new Float64Array(); paths.clear(); count = 0; grid = 1; },
  };
}
