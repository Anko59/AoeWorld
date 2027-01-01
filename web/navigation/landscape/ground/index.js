// The far view's ground gains detail as the camera comes closer: squares of the
// map from sixteen tiles per sample down to single trees, each step faded in
// over the one before. A square is asked for once, when it is first in view.
import { mapRequest } from '/interface/spectate/request.js';
import { SIDE, STRIDE, TEXELS, bytesOf, openLand, paintSquare, putSquare } from '/navigation/landscape/ground/paint.js';
import { createPainter } from '/navigation/landscape/ground/painter.js';
import { createTiles, farmTiles } from '/navigation/landscape/ground/tiles.js';

// Coarse to fine: a sample is `2 ** level` tiles, `tiles` draws every tree.
export const STEPS = [
  ...[4, 3, 2, 1, 0].map(level => ({ level, tiles: false, texel: 2 ** level })),
  { level: 0, tiles: true, texel: 1 / TEXELS },
];
// Length in screen pixels of a texel's side where its step starts to show, and
// how many doublings of the zoom later it has replaced the coarser step.
const SHOWS = .8, FADE = .7;
const REQUESTS = 6, KEEP_BYTES = 72 * 2 ** 20;
// A jump first fills the view this many steps coarser, a sixteenth of the squares.
const FIRST = 2, PAINT_MS = 5;
// Painted squares appear together. Felled trees wait for the next round, longer
// while they are fewer than one sample of the square holds.
const PUBLISH_MS = 120, REPAINT_MS = 2000, RETRY_MS = 2000;

// The finest step at this zoom and how much of it covers the coarser one, or
// the raster under them all.
export function detail(zoom) {
  const side = Math.hypot(64, 32) * zoom;
  let step = STEPS.length - 1;
  while (step > 0 && side * STEPS[step].texel <= SHOWS) step--;
  const share = Math.log2(side * STEPS[step].texel / SHOWS) / FADE;
  return { step, share: Math.max(0, Math.min(1, share)) };
}

// Squares of a step that the screen can show, nearest to its centre first.
export function inView([worldWidth, worldHeight, cx, cy, width, height, zoom], { level }) {
  const span = SIDE * 2 ** level, squares = [];
  const halfWidth = width / 2 / (64 * zoom), halfHeight = height / 2 / (32 * zoom), reach = (halfWidth + halfHeight) / 2;
  const from = c => Math.max(0, Math.floor((c - reach) / span));
  const to = (c, side) => Math.min(Math.ceil(side / span) - 1, Math.floor((c + reach) / span));
  for (let y = from(cy); y <= to(cy, worldHeight); y++) for (let x = from(cx); x <= to(cx, worldWidth); x++) {
    const dx = (x + .5) * span - cx, dy = (y + .5) * span - cy;
    if (Math.abs(dx - dy) <= halfWidth + span && Math.abs(dx + dy) <= halfHeight + span) squares.push([x, y, dx * dx + dy * dy]);
  }
  return squares.sort((a, b) => a[2] - b[2]);
}

export function initGround() {
  const squares = new Map(), felled = createTiles(), planted = createTiles();
  let sown = createTiles();
  const painter = createPainter();
  let hash = null, land = null, sides = [0, 0], loading = 0, quiet = 0, revision = 0, published = 0, unpublished = false, turn = 0;
  // `whole` changes when every square may look different; `fresh` are the places of the rest.
  let whole = 0, fresh = [];
  const wait = ({ level, changed }) => REPAINT_MS * Math.max(1, Math.min(2 ** level, 4 ** level / Math.max(1, changed)));
  const weight = square => (square.canvas ? square.canvas.width ** 2 * 4 : 0) + (square.data?.length ?? 0);
  function forget(key, square) { squares.delete(key); if (square.canvas) square.canvas.width = 0; }
  function clear() {
    painter.stop();
    for (const [key, square] of squares) forget(key, square);
    fresh = []; unpublished = false;
  }
  // The byte budget runs after a paint. A fast pan can leave a new set
  // of downloaded samples behind on every frame without painting any.
  function retireUnpainted() {
    for (const [key, square] of squares) {
      if (!square.canvas && !square.asked && square.turn !== turn) forget(key, square);
    }
  }
  async function load(square) {
    const asked = hash;
    loading++;
    try {
      const response = await fetch(`/maps/${asked}/ground/${square.level}/${square.x}/${square.y}?sheets=2`, mapRequest());
      const data = response.ok ? new Uint8Array(await response.arrayBuffer()) : null;
      if (asked !== hash) return;
      if (data?.length === bytesOf(square.level)) square.data = data;
      else if (response.status === 404) square.empty = true;
      else quiet = performance.now() + RETRY_MS;
    } catch { quiet = performance.now() + RETRY_MS; } finally { loading--; square.asked = false; }
  }
  function paintedSquare(square, now) {
    square.painted = now;
    unpublished = true;
    const size = 2 ** square.level, x = (square.x * SIDE - 1) * size, y = (square.y * SIDE - 1) * size;
    fresh.push([x, y, x + STRIDE * size, y + STRIDE * size]);
  }
  // Squares showing changed tiles are painted again.
  function damage(changed, farm = false) {
    for (const square of squares.values()) {
      const size = 2 ** square.level;
      // A square also shows one sample of its neighbours.
      const from = [square.x, square.y].map(at => (at * SIDE - 1) * size), span = STRIDE * size;
      for (const { box, tiles } of changed) {
        if (box[2] < from[0] || box[3] < from[1] || box[0] >= from[0] + span || box[1] >= from[1] + span) continue;
        square.due = true; square.changed += tiles;
        if (farm) square.farmChanged = true;
      }
    }
  }
  const sow = (rows, at, gone) => {
    const tiles = farmTiles(rows, at);
    if (tiles.length) damage(sown.change(gone ? [] : tiles, gone ? tiles : []), true);
  };
  return {
    // Hears of the buildings as the settlements do: farms are part of the ground.
    farms: {
      add: (rows, at) => sow(rows, at, false), remove: (rows, at) => sow(rows, at, true),
      // A new match starts with no farm.
      clear() { sown = createTiles(); for (const square of squares.values()) square.due = square.farmChanged = true; },
    },
    get revision() { return revision; },
    get whole() { return whole; },
    memory() {
      // The finest two steps can share the same downloaded samples.
      const seen = new Set();
      let bytes = 0;
      for (const square of squares.values()) {
        bytes += weight(square);
        if (!square.data) continue;
        if (seen.has(square.data)) bytes -= square.data.byteLength;
        else seen.add(square.data);
      }
      return { bytes, squares: squares.size, loading };
    },
    // Boxes of tiles around the squares painted since the last call.
    changes() { const boxes = fresh; fresh = []; return boxes; },
    // What is felled stays: the client says what changed, on a new map too.
    release: clear,
    reset(next) { hash = next; land = null; clear(); quiet = 0; revision++; whole++; },
    raster(value) {
      painter.stop();
      land = value ? openLand(value) : null;
      for (const square of squares.values()) { square.due = true; square.painted = -Infinity; }
      revision++; whole++;
    },
    // `trees` are those the match placed, which the prepared map does not hold.
    felled(gone, standing, trees = [], removed = []) {
      const changed = [...felled.change(gone, standing), ...planted.change(trees, removed)];
      if (changed.length) damage(changed);
    },
    // Asks for and paints what this view lacks, the coarse step first, for a
    // few milliseconds per frame.
    prepare(state, now) {
      if (!hash || !land) return;
      sides = [state[0], state[1]]; turn++;
      const { step, share } = detail(state[6]);
      // Far out a sample is less than a pixel: the raster says as much.
      if (share === 0 && step === 0) { clear(); return; }
      let painted = false;
      for (const { key, square, pixels } of painter.take()) {
        if (squares.get(key) !== square) continue;
        square.canvas = putSquare(square, pixels);
        paintedSquare(square, now);
        painted = true;
      }
      const begun = performance.now(), steps = new Set([Math.max(0, step - FIRST), share < 1 ? Math.max(0, step - 1) : step, step]);
      for (const index of steps) {
        const { level, tiles } = STEPS[index];
        for (const [x, y] of inView(state, STEPS[index])) {
          const key = `${index}/${x}/${y}`;
          let square = squares.get(key);
          if (!square) squares.set(key, square = { level, tiles, x, y, painted: -Infinity, changed: 0, due: true });
          square.turn = turn;
          // The two finest steps are drawn from the same samples.
          const twin = level === 0 ? squares.get(`${tiles ? index - 1 : index + 1}/${x}/${y}`) : null;
          square.data ??= twin?.data; square.empty ||= twin?.empty;
          if (square.empty) continue;
          if (!square.data) {
            if (!square.asked && !twin?.asked && loading < REQUESTS && now >= quiet) { square.asked = true; void load(square); }
          } else if (square.due && (!painted || performance.now() - begun < PAINT_MS) && now - square.painted >= (square.farmChanged ? PUBLISH_MS : wait(square))) {
            if (tiles && !painter.available(square)) continue;
            square.sides = sides;
            const counts = { felled: felled.counts(square), planted: planted.counts(square), sown: sown.counts(square) };
            // Changes arriving while this picture is made set due again.
            square.due = square.farmChanged = false; square.changed = 0;
            if (tiles && painter.start(key, square, land, counts)) continue;
            square.canvas = paintSquare(square, land, counts);
            paintedSquare(square, now);
            painted = true;
          }
        }
      }
      retireUnpainted();
      let bytes = painted ? [...squares.values()].reduce((sum, square) => sum + weight(square), 0) : 0;
      if (bytes > KEEP_BYTES) {
        for (const [key, square] of [...squares].sort((a, b) => a[1].turn - b[1].turn)) {
          if (bytes <= KEEP_BYTES || square.turn === turn) break;
          bytes -= weight(square);
          forget(key, square);
        }
      }
      if (unpublished && (!painted || now - published >= PUBLISH_MS)) { unpublished = false; published = now; revision++; }
    },
    // Draws the squares over the raster, or instead of it: `base` paints it.
    draw(context, state, base) {
      const { step, share } = detail(state[6]);
      if (share === 0 && step === 0) { base(); return 0; }
      const ready = index => {
        let whole = true;
        const list = inView(state, STEPS[index]).map(([x, y]) => squares.get(`${index}/${x}/${y}`)).filter(square => {
          if (!square?.canvas) whole = false;
          return square?.canvas;
        });
        return { list, whole, index };
      };
      const layers = [];
      for (let index = step; index >= 0; index--) {
        const layer = ready(index);
        layers.unshift(layer);
        if (layer.whole && (index < step || share === 1)) break;
      }
      if (!layers[0].whole || (layers.length === 1 && share < 1)) base();
      let drawn = 0;
      for (const { list, index } of layers) {
        context.globalAlpha = index === step ? share : 1;
        const size = 2 ** STEPS[index].level;
        for (const { canvas, x, y } of list) {
          drawSquare(context, canvas, x, y, size);
          drawn++;
        }
      }
      context.globalAlpha = 1;
      return drawn;
    },
  };
}

// Keep one sample of overlap so the projected edges leave no hairline.
// The top and left borders can see all three samples used for cliff light.
// The bottom and right borders cannot, so leave those to the next square.
export function drawSquare(context, canvas, x, y, size) {
  const source = canvas.width * (SIDE + 1) / STRIDE, span = (SIDE + 1) * size;
  context.drawImage(canvas, 0, 0, source, source, (x * SIDE - 1) * size, (y * SIDE - 1) * size, span, span);
}
