const MAX_BYTES = 24 * 1024 * 1024;
const MAX_AXIS = 768;
const FIRST_RETRY_MS = 1000;
const MAX_RETRY_MS = 30000;

function prepare({ samples, borders, labels }) {
  if (!Number.isInteger(samples) || samples < 1 || samples > MAX_AXIS
      || !Array.isArray(borders) || borders.length > 2 * samples * (samples + 1)
      || !Array.isArray(labels) || labels.length > Math.ceil(samples / 8) ** 2) {
    throw new Error('Invalid province map');
  }
  const lines = new Path2D();
  for (const [x, y, nx, ny] of borders) {
    lines.moveTo(x, y);
    lines.lineTo(nx, ny);
  }
  return { samples, lines, count: borders.length, labels };
}

export function initProvinces(changed) {
  let hash = '', data = null, pending = null;
  let retryAt = 0, retryDelay = FIRST_RETRY_MS;
  let renderKey = '', screenLines = null;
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
  }

  function scheduleRetry() {
    retryAt = performance.now() + retryDelay;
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

  return { reset, load, retry, borders, labels };
}
