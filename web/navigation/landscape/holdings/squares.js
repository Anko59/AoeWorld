// Paints the realms' land into squares of the screen plane that stay while the
// camera moves. A square is painted again only when a realm on it changed.
import { actorColour } from '/minimap.js';
import { addClipped, outline, thin } from '/navigation/landscape/holdings/outline.js';

const SIDE = 512;
// Rings of the glow inside a border, [width in px, opacity], widest first.
const GLOW = [[22, .05], [18, .05], [14, .06], [11, .07], [8, .08], [5, .09]];
// Half the widest line on the screen, stretched by the isometric plane.
const REACH = 48;

// The realm's loops with no more detail than a quarter of a pixel shows, kept
// for the current zoom band and the visible squares only.
function loops(realm, zoom, scale) {
  const level = Math.floor(Math.log2(.25 / (91 * zoom * scale)));
  realm.loops ??= outline(realm.runs, realm.rows);
  if (level < -1) { realm.thinned = null; return realm.loops; }
  if (realm.thinned?.level !== level) {
    realm.thinned = { level, list: realm.loops.map(loop => thin(loop, 2 ** level)) };
  }
  return realm.thinned.list;
}

const bounds = (realm, { a, b, c, d }) => {
  const [left, top, right, bottom] = realm.box;
  // Only the isometric plane has the realm's x - y and x + y as its axes.
  return a === -c && b === d ? [left * a, top * b, right * a, bottom * b] : [-Infinity, -Infinity, Infinity, Infinity];
};
const touches = (box, x, y, w, h, margin) => box[2] >= x - margin && box[0] <= x + w + margin && box[3] >= y - margin && box[1] <= y + h + margin;

// Every realm is painted in its player colour, the one its units wear, inside
// the rectangle 0, 0, w, h of `context`.
function paint(context, matrix, realms, w, h, { zoom, scale, continent }) {
  const px = 1 / (57 * zoom * scale), reach = REACH / scale, { a, b, c, d, e, f } = matrix;
  const planes = [[a, c, e + reach], [-a, -c, w + reach - e], [b, d, f + reach], [-b, -d, h + reach - f]];
  for (const realm of realms) {
    const path = new Path2D();
    let points = 0;
    for (const loop of loops(realm, zoom, scale)) points += addClipped(path, loop, planes);
    if (!points) continue;
    context.save();
    context.setTransform(matrix);
    context.lineJoin = 'round'; context.lineCap = 'round';
    context.fillStyle = context.strokeStyle = actorColour(realm.colour);
    context.globalAlpha = continent ? .46 : realm.seat === 'own' ? .09 : realm.seat === 'hostile' ? .4 : .2;
    context.fill(path, 'evenodd');
    context.save();
    context.clip(path, 'evenodd');
    for (const [width, alpha] of GLOW) {
      context.globalAlpha = alpha; context.lineWidth = 2 * width * px;
      context.stroke(path);
    }
    context.restore();
    context.globalAlpha = .55; context.strokeStyle = '#17110a'; context.lineWidth = 3.4 * px;
    context.stroke(path);
    context.globalAlpha = 1; context.strokeStyle = actorColour(realm.colour); context.lineWidth = 1.8 * px;
    context.stroke(path);
    context.restore();
  }
}

export function createSquares() {
  const squares = new Map(), whole = document.createElement('canvas');
  const nothing = () => {};
  let style = '', quiet = nothing;
  const release = (at, square) => { squares.delete(at); if (square.canvas) square.canvas.width = 0; };
  const clear = () => { for (const [at, square] of squares) release(at, square); };
  // Paints one square unless it still shows these realms as they are.
  function square(i, j, matrix, realms, revision, look) {
    const at = `${i},${j}`;
    let kept = squares.get(at);
    if (kept?.revision === revision) return kept;
    const margin = REACH / look.scale;
    const here = realms.filter(realm => touches(realm.bounds, i * SIDE, j * SIDE, SIDE, SIDE, margin));
    const shows = here.map(realm => `${realm.version}${realm.seat}`).join();
    if (!here.length) {
      if (kept?.canvas) release(at, kept);
      // Remember the empty square for ahead(), without a MiB of pixels.
      if (!kept || kept.canvas) squares.set(at, kept = { canvas: null, i, j });
    } else if (kept?.shows !== shows) {
      if (!kept?.canvas) {
        kept = { canvas: document.createElement('canvas'), i, j };
        kept.canvas.width = kept.canvas.height = SIDE;
        squares.set(at, kept);
      }
      const context = kept.canvas.getContext('2d');
      context.resetTransform(); context.clearRect(0, 0, SIDE, SIDE);
      paint(context, new DOMMatrix([matrix.a, matrix.b, matrix.c, matrix.d, -i * SIDE, -j * SIDE]), here, SIDE, SIDE, look);
      kept.shows = shows; kept.painted = true;
    }
    kept.revision = revision;
    return kept;
  }
  return {
    // `revision` changes whenever a realm does: its `version` or its `seat`.
    draw(context, matrix, realms, revision, look) {
      const { width, height } = context.canvas, { a, b, c, d } = matrix;
      const next = [a, b, c, d, look.zoom, look.scale, look.continent].join();
      const x = Math.round(matrix.e), y = Math.round(matrix.f);
      // Include the full ring of squares ahead(), even at a partial edge.
      for (const realm of realms) {
        realm.bounds = bounds(realm, matrix);
        if (!touches(realm.bounds, -x, -y, width, height, 2 * SIDE + REACH / look.scale)) {
          realm.loops = realm.thinned = null;
        }
      }
      if (next !== style) {
        // The zoom still moves: squares would not outlive this frame. It goes
        // through a layer of its own, on whole pixels, to look as they will.
        style = next; quiet = nothing; clear();
        const visible = realms.filter(realm => touches(realm.bounds, -x, -y, width, height, REACH / look.scale));
        if (whole.width !== width || whole.height !== height) { whole.width = width; whole.height = height; }
        const layer = whole.getContext('2d');
        layer.resetTransform(); layer.clearRect(0, 0, width, height);
        paint(layer, new DOMMatrix([a, b, c, d, x, y]), visible, width, height, look);
        context.resetTransform();
        context.drawImage(whole, 0, 0);
        return;
      }
      if (whole.width) whole.width = 0;
      const [left, top, right, bottom] = [-x, -y, width - 1 - x, height - 1 - y].map(at => Math.floor(at / SIDE));
      context.resetTransform();
      let painted = 0;
      for (let j = top; j <= bottom; j++) for (let i = left; i <= right; i++) {
        const kept = square(i, j, matrix, realms, revision, look);
        if (kept.painted) { painted++; kept.painted = false; }
        if (kept.canvas) context.drawImage(kept.canvas, i * SIDE + x, j * SIDE + y);
      }
      // A quiet frame prepares one square beyond the edge, so the next column
      // or row does not arrive all at once.
      quiet = () => {
        for (let j = top - 1; j <= bottom + 1; j++) for (let i = left - 1; i <= right + 1; i++) {
          if ((i >= left && i <= right && j >= top && j <= bottom) || squares.get(`${i},${j}`)?.revision === revision) continue;
          const kept = square(i, j, matrix, realms, revision, look);
          if (kept.painted) { kept.painted = false; return; }
        }
      };
      if (!painted) quiet();
      for (const [at, old] of squares) {
        if (old.i < left - 1 || old.i > right + 1 || old.j < top - 1 || old.j > bottom + 1) release(at, old);
      }
    },
    ahead: () => quiet(),
    clear() { style = ''; quiet = nothing; clear(); if (whole.width) whole.width = 0; },
  };
}
