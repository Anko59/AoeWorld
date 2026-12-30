import { createSquares } from '/navigation/landscape/holdings/squares.js';

// The HUD packs a seat id above the low 24 colour bits of a land run.
export const holdingOwner = key => Math.floor(key / 0x1000000);

// Below this zoom use the continent ownership wash.
export const CONTINENT_ZOOM = 0.003;
const STRIP = 96;

let versions = 0;
// One realm's land from its runs [x0, y, x1, ...].
function createRealm(colour, runs, rows) {
  const realm = { colour, runs, version: ++versions, seat: '', parts: new Map(), box: [Infinity, Infinity, -Infinity, -Infinity], rows, loops: null, thinned: null }, { box, parts } = realm;
  for (let i = 0; i < runs.length; i += 3) {
    const x0 = runs[i], y = runs[i + 1], x1 = runs[i + 2];
    // The weighted centre of a realm's land places its name, per strip, so
    // a name can follow the part of the realm in view.
    const area = (x1 - x0) * rows, index = Math.floor(y / STRIP);
    let part = parts.get(index);
    if (!part) parts.set(index, part = { len: 0, sx: 0, sy: 0 });
    part.len += area; part.sx += area * (x0 + x1) / 2; part.sy += area * (y + rows / 2);
    // Isometric bounds: x - y and x + y.
    box[0] = Math.min(box[0], x0 - y - rows); box[2] = Math.max(box[2], x1 - y);
    box[1] = Math.min(box[1], x0 + y); box[3] = Math.max(box[3], x1 + y + rows);
  }
  return realm;
}
const equal = (a, b) => { if (a.length !== b.length) return false; for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false; return true; };

// Realms outlined at HUD cadence from authorized row runs; a realm whose runs
// did not change keeps its outline and the ground painted with it.
export function initHoldings() {
  const squares = createSquares();
  let previous = new Float64Array(), paths = new Map(), count = 0, grid = 1, revision = 0, seats = null;
  let pending = false;
  function release() {
    squares.clear();
    paths.clear();
    seats = null;
    pending = previous.length > 0;
  }
  // Many reports can arrive in the close view. Derive only the latest
  // one, when the layer is actually drawn.
  function prepare() {
    pending = false;
    count = 0;
    const runs = new Map(), before = paths;
    for (let i = 0; i + 3 < previous.length; i += 4) {
      const x0 = previous[i], y = previous[i + 1], x1 = previous[i + 2], colour = previous[i + 3];
      if (!Number.isFinite(x0 + y + x1 + colour) || x1 <= x0) continue;
      const list = runs.get(colour);
      if (list) list.push(x0, y, x1); else runs.set(colour, [x0, y, x1]);
      count++;
    }
    seats = null; paths = new Map();
    for (const [colour, list] of runs) {
      const old = before.get(colour);
      paths.set(colour, old && old.rows === grid && equal(old.runs, list) ? old : createRealm(colour, list, grid));
    }
  }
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
      if (previous.length !== values.length) previous = new Float64Array(values.length);
      previous.set(values);
      grid = rows; pending = true;
      return true;
    },
    draw(context, plane, zoom, enabled, level = 1, scale = 1, land = null) {
      if (!enabled || !previous.length) { release(); return 0; }
      if (pending) prepare();
      if (!count) { squares.clear(); return 0; }
      plane();
      if (seats?.land !== land) {
        seats = { land }; revision++;
        for (const realm of paths.values()) {
          const seat = land?.get(holdingOwner(realm.colour));
          realm.seat = seat?.own ? 'own' : seat?.hostile ? 'hostile' : '';
        }
      }
      squares.draw(context, context.getTransform(), [...paths.values()], revision,
        { zoom, scale, continent: level === 2 && zoom < CONTINENT_ZOOM });
      return count;
    },
    // Prepares the land just outside the view that `draw` last showed.
    ahead: squares.ahead,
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
        // On a new map even the largest towns may be smaller than a
        // word. Keep the leader legible until the first borders expand.
        if (drawn && wide > Math.sqrt(len * 4096 * zoom * zoom) * 1.6) continue;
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
    // The painted land is only needed while the far view shows.
    release,
    reset() { previous = new Float64Array(); release(); count = 0; grid = 1; },
  };
}
