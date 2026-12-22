import { actorColour } from '/minimap.js';
import { classPaths, decodeCells, holders } from '/navigation/landscape/provinces/fills.js';

const MAX_BYTES = 24 * 1024 * 1024;
const MAX_AXIS = 768;
const FIRST_RETRY_MS = 1000;
const MAX_RETRY_MS = 30000;

function prepare({ samples, borders, labels, cells }) {
  if (!Number.isInteger(samples) || samples < 1 || samples > MAX_AXIS
      || !Array.isArray(cells) || cells.length > samples * samples
      || !Array.isArray(borders) || borders.length > 2 * samples * (samples + 1)
      || !Array.isArray(labels) || labels.length > Math.ceil(samples / 8) ** 2) {
    throw new Error('Invalid province map');
  }
  const lines = new Path2D();
  for (const [x, y, nx, ny] of borders) {
    lines.moveTo(x, y);
    lines.lineTo(nx, ny);
  }
  return { samples, lines, count: borders.length, labels, grid: decodeCells(cells, samples) };
}

export function initProvinces(changed) {
  let hash = '', data = null, pending = null;
  let retryAt = 0, retryDelay = FIRST_RETRY_MS;
  let renderKey = '', screenLines = null;
  let governed = new Set(), governedKey = '';
  let rows = new Float64Array(0), rowsRevision = 0, classKey = '', classes = null;
  let fillKey = '', screenFills = null, hatch = null;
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
    renderKey = '';
    screenLines = null;
    classKey = '';
    classes = null;
    fillKey = '';
    screenFills = null;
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
      const response = await fetch(`/maps/${hash}/provinces`, { signal: controller.signal });
      if (pending !== controller) return;
      if (!response.ok) {
        if (response.status === 408 || response.status === 429 || response.status >= 500) scheduleRetry();
        return;
      }
      const size = Number(response.headers.get('content-length'));
      if (!(size > 0) || size > MAX_BYTES) return;
      const view = prepare(await response.json());
      if (pending !== controller) return;
      data = view;
      changed();
    } catch (error) {
      if (pending === controller) scheduleRetry();
      if (!controller.signal.aborted) console.warn('Province map could not load', error);
    } finally {
      clearTimeout(timeout);
      if (pending === controller) pending = null;
    }
  }

  // Buildings in rows of ten and the ids of the provinces with your Governor;
  // true when either changed.
  function buildings(values, seated = []) {
    const key = seated.join();
    if (key === governedKey && values.length === rows.length
        && values.every((value, i) => value === rows[i])) return false;
    governedKey = key;
    governed = new Set(seated);
    rows = new Float64Array(values);
    rowsRevision++;
    return true;
  }

  function hatchPattern(context) {
    if (!hatch) {
      const tile = document.createElement('canvas');
      tile.width = tile.height = 8;
      const paint = tile.getContext('2d');
      paint.strokeStyle = '#b3261e59';
      paint.lineWidth = 1.5;
      paint.beginPath();
      paint.moveTo(-1, 9); paint.lineTo(9, -1);
      paint.moveTo(-1, 1); paint.lineTo(1, -1);
      paint.moveTo(7, 9); paint.lineTo(9, 7);
      paint.stroke();
      hatch = context.createPattern(tile, 'repeat');
    }
    return hatch;
  }

  // Owned, ungoverned and enemy provinces under everything else; water stays bare.
  function fills(context, state, scale) {
    if (!data) return 0;
    const [side, , cx, cy, width, height, zoom] = state;
    const held = `${rowsRevision},${side}`;
    if (classKey !== held) {
      classes = classPaths(data.grid, data.samples, holders(rows, data.grid, data.samples, side, governed));
      classKey = held;
      fillKey = '';
    }
    const key = [held, cx, cy, width, height, zoom].join(',');
    if (fillKey !== key) {
      const tile = side / data.samples;
      const matrix = new DOMMatrix([
        64 * zoom * tile, 32 * zoom * tile, -64 * zoom * tile, 32 * zoom * tile,
        width / 2 - (cx - cy) * 64 * zoom, height / 2 - (cx + cy) * 32 * zoom,
      ]);
      const place = path => { const out = new Path2D(); out.addPath(path, matrix); return out; };
      screenFills = {
        fills: classes.fills.map(fill => ({ ...fill, path: place(fill.path) })),
        outline: place(classes.outline),
      };
      fillKey = key;
    }
    context.save();
    context.setTransform(1, 0, 0, 1, 0, 0);
    const order = { enemy: 0, owned: 1, ungoverned: 2 };
    let count = 0;
    for (const fill of [...screenFills.fills].sort((a, b) => order[a.state] - order[b.state])) {
      if (fill.state === 'ungoverned') {
        context.fillStyle = hatchPattern(context);
        context.globalAlpha = 1;
      } else {
        context.fillStyle = actorColour(fill.colour);
        context.globalAlpha = fill.state === 'owned' ? 0.16 : 0.06;
      }
      context.fill(fill.path);
      count++;
    }
    context.globalAlpha = 1;
    context.strokeStyle = '#b3261e';
    context.lineWidth = 1.5 / scale;
    context.setLineDash([5 / scale, 4 / scale]);
    context.stroke(screenFills.outline);
    context.restore();
    return count;
  }

  function borders(context, state, scale) {
    if (!data) return 0;
    const [side, , cx, cy, width, height, zoom] = state;
    const key = [side, cx, cy, width, height, zoom].join(',');
    if (renderKey !== key) {
      const tile = side / data.samples;
      screenLines = new Path2D();
      screenLines.addPath(data.lines, new DOMMatrix([
        64 * zoom * tile, 32 * zoom * tile, -64 * zoom * tile, 32 * zoom * tile,
        width / 2 - (cx - cy) * 64 * zoom, height / 2 - (cx + cy) * 32 * zoom,
      ]));
      renderKey = key;
    }
    context.save();
    context.lineJoin = 'round';
    context.lineCap = 'round';
    context.strokeStyle = '#21160ee6';
    context.lineWidth = 2.8 / scale;
    context.stroke(screenLines);
    context.strokeStyle = '#d9ac67e6';
    context.lineWidth = 1.15 / scale;
    context.stroke(screenLines);
    context.restore();
    return data.count;
  }

  function labels(context, project, width, height, scale, zoom, space) {
    if (!data) return 0;
    context.save();
    context.font = `bold ${17 / scale}px 'Linux Libertine', serif`;
    context.textAlign = 'center';
    context.textBaseline = 'middle';
    context.lineJoin = 'round';
    context.lineWidth = 3.5 / scale;
    context.strokeStyle = '#281a10';
    context.fillStyle = '#f7dfa8';
    let count = 0;
    for (const { at, area, name } of data.labels) {
      const [x, y] = project([at.x + 0.5, at.y + 0.5]);
      if (x < 0 || y < 0 || x >= width || y >= height) continue;
      const half = context.measureText(name).width / 2 + 5 / scale;
      if (Math.sqrt(area) * 85 * zoom < half || x - half < 0 || x + half > width) continue;
      const bounds = [(x - half) * scale, y * scale - 10, (x + half) * scale, y * scale + 10];
      if (!space.free(...bounds)) continue;
      space.take(...bounds, -1);
      context.strokeText(name, x, y);
      context.fillText(name, x, y);
      count++;
    }
    context.restore();
    return count;
  }

  function retry() {
    if (!data && !pending) resetRetry();
    return load();
  }

  return { reset, load, retry, buildings, fills, borders, labels };
}
