import { actorColour } from '/minimap.js';
import { createPicture } from '/navigation/landscape/layout/picture.js';
import { borderBlocks, exploreBorders, paintBorders } from '/navigation/landscape/provinces/borders.js';
import { classPaths, countBuildings, decodeCells, holdersOf, sameHolders, tally } from '/navigation/landscape/provinces/fills.js';
import { mapRequest } from '/interface/spectate/request.js';
import { setProvinceMap } from '/navigation/landscape/provinces/names.js';

const MAX_BYTES = 24 * 1024 * 1024;
const MAX_AXIS = 768;
const FIRST_RETRY_MS = 1000;
const MAX_RETRY_MS = 30000;
const TINT = { enemy: 0.06, owned: 0.2, ungoverned: 0.08 };

function prepare({ samples, borders, labels, cells }) {
  if (!Number.isInteger(samples) || samples < 1 || samples > MAX_AXIS
      || !Array.isArray(cells) || cells.length > samples * samples
      || !Array.isArray(borders) || borders.length > 2 * samples * (samples + 1)
      || !Array.isArray(labels) || labels.length > Math.ceil(samples / 8) ** 2) {
    throw new Error('Invalid province map');
  }
  return { samples, lines: borderBlocks(borders), labels, grid: decodeCells(cells, samples) };
}

// The grid is square: it covers the longer side of a map that is not.
const sideOf = ([worldWidth, worldHeight]) => Math.max(worldWidth, worldHeight);

// The sample grid on the screen.
function gridMatrix(state, samples) {
  const [, , cx, cy, width, height, zoom] = state, tile = sideOf(state) / samples;
  return new DOMMatrix([64 * zoom * tile, 32 * zoom * tile, -64 * zoom * tile, 32 * zoom * tile,
    width / 2 - (cx - cy) * 64 * zoom, height / 2 - (cx + cy) * 32 * zoom]);
}
const place = (path, matrix) => { const out = new Path2D(); out.addPath(path, matrix); return out; };

export function initProvinces(changed, fog) {
  let hash = '', data = null, pending = null, ground = null;
  let retryAt = 0, retryDelay = FIRST_RETRY_MS;
  const fillPicture = createPicture(), borderPicture = createPicture();
  let governed = new Set(), governedKey = '';
  let rows = new Float64Array(0), classes = null, classRevision = 0, held = new Map(), vacancies = 0;
  // Buildings per province and realm on a map of `countedSide` tiles; `stale` until the holders follow them.
  let counts = null, countedSide = 0, stale = true;
  function resetRetry() {
    retryAt = 0;
    retryDelay = FIRST_RETRY_MS;
  }
  function reset(next) {
    pending?.abort();
    pending = null;
    resetRetry();
    hash = next;
    data = null;
    release();
    counts = classes = null;
    held = new Map();
    setProvinceMap(null);
    // The chronicle names provinces too, in the close view as well.
    load();
  }

  function scheduleRetry() {
    retryAt = performance.now() + retryDelay;
    setTimeout(changed, retryDelay);
    retryDelay = Math.min(retryDelay * 2, MAX_RETRY_MS);
  }

  async function load() {
    if (!hash || data || pending || performance.now() < retryAt) return;
    retryAt = Infinity;
    const controller = new AbortController();
    pending = controller;
    const timeout = setTimeout(() => controller.abort(), 15000);
    try {
      const response = await fetch(`/maps/${hash}/provinces`, { ...mapRequest(), signal: controller.signal });
      if (pending !== controller) return;
      if (!response.ok) {
        if (response.status === 408 || response.status === 429 || response.status >= 500) scheduleRetry();
        return;
      }
      const size = Number(response.headers.get('content-length'));
      if (!(size > 0) || size > MAX_BYTES) return;
      const view = prepare(await response.json());
      if (pending !== controller) return;
      data = view; ground = null;
      setProvinceMap(view);
      changed();
    } catch (error) {
      if (pending === controller) scheduleRetry();
      if (!controller.signal.aborted) console.warn('Province map could not load', error);
    } finally {
      clearTimeout(timeout);
      if (pending === controller) pending = null;
    }
  }

  // Changed buildings in rows of ten, null when they are the same, and the ids of the provinces with your Governor;
  // true when either changed. `told`: add() and remove() heard of each change.
  function buildings(values, seated = [], told = false) {
    const key = seated.join();
    if (key === governedKey && !values) return false;
    governedKey = key;
    governed = new Set(seated);
    rows = values ?? rows;
    if (values && !told) counts = null;
    stale = true;
    return true;
  }
  const count = n => (values, at) => { if (counts) tally(counts, values, at, data.grid, data.samples, countedSide, n); };

  // Owned, ungoverned and enemy provinces under everything else; water stays bare.
  // Yours are in your colour, paler while no Governor sits in them.
  // Changes whenever the fills would: another province is held or let go.
  function revision(state) {
    if (!data) return 0;
    if (!counts || countedSide !== sideOf(state)) {
      countedSide = sideOf(state); stale = true;
      counts = countBuildings(rows, data.grid, data.samples, countedSide);
    }
    if (stale) {
      const next = holdersOf(counts, governed);
      // One more house rarely changes who holds a province.
      if (!classes || !sameHolders(held, next)) { classes = classPaths(data.grid, data.samples, next); classRevision++; }
      held = next; stale = false;
    }
    return classRevision;
  }
  function fills(context, state) {
    if (!data) return 0;
    revision(state);
    if (classes.length) fillPicture.draw(context, gridMatrix(state, data.samples), classRevision, paintFills);
    return classes.length;
  }

  function paintFills(context, matrix) {
    context.save();
    context.setTransform(1, 0, 0, 1, 0, 0);
    const order = { enemy: 0, owned: 1, ungoverned: 2 };
    for (const fill of [...classes].sort((a, b) => order[a.state] - order[b.state])) {
      context.fillStyle = actorColour(fill.colour);
      context.globalAlpha = TINT[fill.state];
      context.fill(place(fill.path, matrix));
    }
    context.restore();
  }

  function borders(context, state, scale) {
    if (!data) return 0;
    const [worldWidth, worldHeight] = state, matrix = gridMatrix(state, data.samples);
    const now = [fog.disabled, fog.ground, worldWidth, worldHeight].join();
    if (now !== ground) {
      ground = now;
      const tile = sideOf(state) / data.samples, reach = 3 / scale / matrix.b;
      const boxes = exploreBorders(data.lines, (x, y) => known(x * tile, y * tile, state));
      // As much wider as the strokes are.
      borderPicture.spoil(boxes.map(([x0, y0, x1, y1]) => [x0 - reach, y0 - reach, x1 + reach, y1 + reach]));
    }
    borderPicture.draw(context, matrix, scale, (to, at, part) => paintBorders(to, at, data.lines, scale, part));
    return data.lines.reduce((sum, { shown }) => sum + shown, 0);
  }

  // Whether you ever saw this place, in tiles. The far edges belong to the last tile.
  const known = (x, y, [worldWidth, worldHeight]) => fog.disabled
    || fog.explored(Math.min(x, worldWidth - 1) / worldWidth, Math.min(y, worldHeight - 1) / worldHeight);

  // The holder of the province at a place on the map, in tiles.
  function holderAt({ x, y }, side) {
    const cell = at => Math.min(data.samples - 1, Math.floor((at + 0.5) * data.samples / side));
    return held.get(data.grid[cell(y) * data.samples + cell(x)]);
  }

  function labels(context, project, state, scale, space) {
    if (!data) return 0;
    const [, , , , width, height, zoom] = state, side = sideOf(state);
    context.save();
    const named = `bold ${17 / scale}px 'Linux Libertine', serif`, noted = `${12 / scale}px 'Linux Libertine', serif`;
    context.font = named;
    context.textAlign = 'center';
    context.textBaseline = 'middle';
    context.lineJoin = 'round';
    context.lineWidth = 3.5 / scale;
    context.strokeStyle = '#281a10';
    context.fillStyle = '#f7dfa8';
    let count = 0;
    vacancies = 0;
    for (const { at, area, name } of data.labels) {
      const [x, y] = project([at.x + 0.5, at.y + 0.5]);
      if (x < 0 || y < 0 || x >= width || y >= height || !known(at.x + 0.5, at.y + 0.5, state)) continue;
      const half = context.measureText(name).width / 2 + 5 / scale;
      if (Math.sqrt(area) * 85 * zoom < half || x - half < 0 || x + half > width) continue;
      // Yours without a Governor says so, under its name.
      const vacant = holderAt(at, side)?.state === 'ungoverned';
      const bounds = [(x - half) * scale, y * scale - 10, (x + half) * scale, y * scale + (vacant ? 22 : 10)];
      if (!space.free(...bounds)) continue;
      space.take(...bounds, -1);
      context.strokeText(name, x, y);
      context.fillText(name, x, y);
      if (vacant) {
        context.font = noted;
        context.strokeText('no Governor', x, y + 15 / scale);
        context.fillText('no Governor', x, y + 15 / scale);
        context.font = named;
        vacancies++;
      }
      count++;
    }
    context.restore();
    return count;
  }

  function retry() {
    if (!data && !pending) resetRetry();
    return load();
  }

  // Frees the pictures; the next frame paints them again.
  const release = () => { fillPicture.clear(); borderPicture.clear(); };

  // Fills in the strong colours of the page's own realm, governed or not.
  const own = () => classes?.filter(fill => fill.state !== 'enemy').length ?? 0;

  return { get own() { return own(); }, get vacancies() { return vacancies; }, reset, release, load, retry, buildings, add: count(1), remove: count(-1), revision, fills, borders, labels };
}
