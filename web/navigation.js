// The strategic map is one bounded raster per map; it never requests detailed world chunks.
import { MAX_MINIMAP_BYTES, decodeMinimap } from '/minimap.js';
import { initStrategic } from '/navigation/strategic.js';
import { initMinimapView } from '/navigation/view.js';
import { initAlerts } from '/navigation/minimap/alerts.js';
import { initKings } from '/navigation/minimap/kings.js';
import { initFlares } from '/navigation/minimap/flares.js';
import { initMinimapOrders } from '/navigation/minimap/orders.js';
import { initFogMap } from '/navigation/fog.js';
import { initViews } from '/navigation/views.js';
import { combatStatistics } from '/interface/combat-statistics.js';

const MAX_NUMBER_TEXT = 64;

// Preserve literal values and last-key-wins semantics of existing camera links.
export function parseCameraFragment(hash) {
  const values = new Float64Array([NaN, NaN, NaN, 0]);
  const source = hash.replace(/^#+/, '').split('&').filter(part => part.includes('=')).join('&');
  // The prefix prevents URLSearchParams from stripping a literal leading '?'.
  const params = new URLSearchParams('&' + source.replaceAll('%', '%25').replaceAll('+', '%2B'));
  for (const [key, text] of params) {
    const index = ['x', 'y', 'zoom'].indexOf(key);
    if (index !== -1) {
      // Bounded and unambiguous: a crafted run of digits cannot backtrack.
      const number = text.length <= MAX_NUMBER_TEXT && text.trim() === text
        && /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(text) ? Number(text) : NaN;
      values[index] = Number.isFinite(number)
        ? (index === 2 ? Math.max(1 / 4096, Math.min(3, number)) : number) : NaN;
    } else if (key === 'renderer') {
      values[3] = Math.max(0, ['', 'webgpu', 'webgl2', 'canvas'].indexOf(text));
    }
  }
  return values;
}

export function initNavigation() {
  const panel = document.getElementById('minimap');
  const svg = document.getElementById('minimap-map');
  const toggle = document.getElementById('overview-toggle');
  const close = document.getElementById('minimap-close');
  const title = document.getElementById('minimap-title');
  const image = document.getElementById('minimap-terrain');
  const primary = document.getElementById('minimap-primary');
  const viewport = document.getElementById('minimap-viewport');
  const fog = initFogMap(svg);
  const keys = new Set();
  const groups = Array.from({ length: 10 }, () => new Set());
  const groupPositions = new Map();
  let groupTap = null;
  const output = new Float64Array([0, 0, NaN, NaN, NaN]);
  let world = [1, 1];
  let center = [0, 0];
  let pending = [NaN, NaN];
  let expanded = false;
  let mapHash = null;
  let request = null;
  let retryTimer;
  let samples = 0, rasterUrl = null;
  let panImpulse = [0, 0];

  function rasterState(value) {
    if (panel.dataset.raster !== value) panel.dataset.raster = value;
  }

  function drawRaster(url, signal) {
    return new Promise((resolve, reject) => {
      function finish(error) {
        image.removeEventListener('load', loaded);
        image.removeEventListener('error', failed);
        signal.removeEventListener('abort', aborted);
        if (error) reject(error); else resolve();
      }
      const loaded = () => finish();
      const failed = () => finish(new Error('Minimap image could not be drawn'));
      const aborted = () => finish(new DOMException('Minimap request aborted', 'AbortError'));
      if (signal.aborted) { aborted(); return; }
      image.addEventListener('load', loaded);
      image.addEventListener('error', failed);
      signal.addEventListener('abort', aborted, { once: true });
      image.setAttribute('href', url);
    });
  }

  function overview(value) {
    const opening = value && !expanded;
    const restoreFocus = !value && expanded && panel.contains(document.activeElement);
    expanded = value;
    panel.classList.toggle('expanded', value);
    svg.setAttribute('preserveAspectRatio', !value && document.getElementById('bottom-panel').dataset.frame === 'native' ? 'none' : 'xMidYMid meet');
    toggle.setAttribute('aria-expanded', String(value));
    toggle.setAttribute('aria-label', value ? 'Close whole map' : 'Show whole map');
    panel.dataset.rasterSamples = String(samples);
    title.textContent = `${value ? 'Whole map' : 'Minimap'} · ${samples ? panel.dataset.raster === 'coarse' ? 'coarse terrain' : 'terrain' : 'schematic'}`;
    if (opening) svg.focus();
    else if (restoreFocus) toggle.focus();
  }
  toggle.addEventListener('click', () => overview(!expanded));
  close.addEventListener('click', () => overview(false));

  function editable(target) {
    return target instanceof Element && !!target.closest('input,textarea,select,[contenteditable]');
  }
  function direction(key) {
    return { ArrowLeft: [-1, 0], ArrowRight: [1, 0],
      ArrowUp: [0, -1], ArrowDown: [0, 1] }[key];
  }
  document.addEventListener('keydown', event => {
    if (document.querySelector("dialog[open]") || editable(event.target) || event.ctrlKey || event.metaKey || event.altKey) return;
    const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
    if (key === 'm' && !event.repeat) {
      event.preventDefault();
      overview(!expanded);
    } else if (key === 'Escape' && expanded) {
      overview(false);
    } else if (direction(key)) {
      event.preventDefault();
      if (!event.repeat) {
        const vector = direction(key);
        panImpulse = [panImpulse[0] + vector[0] * 16, panImpulse[1] + vector[1] * 16];
      }
      keys.add(key);
    } else if (key === 'Shift') {
      keys.add(key);
    }
  });
  document.addEventListener('keyup', event => {
    keys.delete(event.key.length === 1 ? event.key.toLowerCase() : event.key);
  });
  function stopPanning() { keys.clear(); panImpulse = [0, 0]; }
  window.addEventListener('blur', () => { stopPanning(); });
  document.addEventListener('visibilitychange', () => { if (document.hidden) stopPanning(); });
  document.addEventListener('focusin', event => { if (editable(event.target)) stopPanning(); });

  const orders = initMinimapOrders(document.getElementById('minimap-pings'));
  const kings = initKings(document.getElementById('minimap-kings'), document.getElementById('king-marks'));
  const flares = initFlares(document.getElementById('minimap-flares'),
    document.getElementById('minimap-signal'), svg, document.getElementById('minimap-flare-news'));
  // The views keep the newest alert only, so a count of them is clock enough.
  let alertCount = 0;
  const alerts = initAlerts(document.getElementById('minimap-alerts'), document.getElementById('minimap-news'),
    ([x, y]) => views.alert(++alertCount, x, y));
  const view = initMinimapView(svg, panel, point => { if (point) pending = point; },
    (point, event) => flares.press(point, event) || orders.press(point, event),
    { alerts, flares, kings, pings: orders, inspectAlert: combatStatistics.alert });
  const views = initViews(([x, y, zoom]) => {
    const hash = `x=${x}&y=${y}&zoom=${zoom}`;
    // Panning and H can move the camera while leaving this fragment intact.
    // Deliver the ordinary camera-fragment event even for an unchanged URL.
    if (location.hash === `#${hash}`) window.dispatchEvent(new HashChangeEvent('hashchange'));
    else location.hash = hash;
  });
  const strategic = initStrategic(fog, view);
  svg.addEventListener('keydown', event => {
    if (flares.keyboard(center, event)) {
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    const delta = direction(event.key);
    if (!delta) return;
    event.preventDefault();
    event.stopPropagation();
    pending = [center[0] + delta[0] * world[0] / 40, center[1] + delta[1] * world[1] / 40];
  });

  function attribute(element, name, value) {
    value = String(value);
    if (element.getAttribute(name) !== value) element.setAttribute(name, value);
  }
  function datum(name, value) {
    value = String(value);
    if (panel.dataset[name] !== value) panel.dataset[name] = value;
  }
  function marker(element, point) {
    const valid = point.every(Number.isFinite);
    element.hidden = !valid;
    attribute(element, 'visibility', valid ? 'visible' : 'hidden');
    if (!valid) return;
    attribute(element, 'r', 2 / view.state().zoom);
    attribute(element, 'cx', Math.max(0, Math.min(256, point[0] / world[0] * 256)));
    attribute(element, 'cy', Math.max(0, Math.min(256, point[1] / world[1] * 256)));
  }

  async function changeMap(hashBytes) {
    const hash = hashBytes.length === 32
      ? Array.from(hashBytes, byte => byte.toString(16).padStart(2, '0')).join('') : '';
    if (hash === mapHash) return;
    mapHash = hash;
    clearTimeout(retryTimer);
    fog(false, []);
    fog.land(null);
    panel.dataset.mapHash = hash;
    rasterState('pending');
    delete panel.dataset.coarseMs; delete panel.dataset.fineMs;
    if (rasterUrl) URL.revokeObjectURL(rasterUrl);
    rasterUrl = null;
    stopPanning();
    view.update(world, center, null);
    view.reset();
    view.actors([]);
    alerts.clear();
    strategic.reset();
    strategic.provinceMap(hash);
    strategic.terrain(null);
    pending = [NaN, NaN];
    request?.abort();
    request = null;
    image.removeAttribute('href');
    samples = 0;
    overview(expanded);
    if (hash) await loadRaster(hash);
  }

  async function loadRaster(hash) {
    // Coarse and fine are the same measured land at different sample spacing.
    // A refinement failure keeps the first usable map and retries only fine.
    if (!samples) rasterState('pending');
    const controller = new AbortController(), started = performance.now();
    request = controller;
    const current = () => mapHash === hash && request === controller;
    const timeout = setTimeout(() => controller.abort(), 45000);
    async function receive(path, stage) {
      const response = await fetch(`/maps/${hash}/${path}`, { signal: controller.signal });
      if (!response.ok || Number(response.headers.get('content-length') ?? 0) > MAX_MINIMAP_BYTES) {
        throw new Error('Minimap raster request failed or exceeded its byte limit');
      }
      const raster = decodeMinimap(await response.arrayBuffer());
      if (!current()) return false;
      if (!raster) throw new Error('Invalid minimap raster');
      // The coarse preview can put a river or sea over dry land when enlarged.
      // Publish fine terrain to the far view as soon as its cells are decoded.
      if (stage === 'fine') strategic.terrain(raster);
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = raster.samples;
      // Decoding already produces CPU pixels. Encode from a CPU backing so
      // publishing the minimap cannot wait on the world's WebGL command queue.
      const context = canvas.getContext('2d', { willReadFrequently: true });
      if (!context) throw new Error('Minimap drawing context unavailable');
      context.putImageData(new ImageData(raster.rgba, raster.samples, raster.samples), 0, 0);
      const blob = await new Promise(resolve => canvas.toBlob(resolve));
      if (!current()) return false;
      if (!blob) throw new Error('Minimap raster could not be encoded');
      const url = URL.createObjectURL(blob);
      try {
        await drawRaster(url, controller.signal);
        if (!current()) return false;
        if (rasterUrl) URL.revokeObjectURL(rasterUrl);
        rasterUrl = url;
        fog.land(raster);
        samples = raster.samples;
        rasterState(stage === 'coarse' ? 'coarse' : 'ready');
        panel.dataset[`${stage}Ms`] = (performance.now() - started).toFixed(1);
        overview(expanded);
        return true;
      } finally {
        if (rasterUrl !== url) URL.revokeObjectURL(url);
      }
    }
    try {
      if (!samples) {
        try { if (!await receive('minimap/coarse', 'coarse')) return; }
        catch (error) { if (controller.signal.aborted || !current()) throw error; }
      }
      await receive('minimap', 'fine');
    } catch (error) {
      if (current()) {
        if (samples && rasterUrl) { image.setAttribute('href', rasterUrl); rasterState('coarse'); }
        else { image.removeAttribute('href'); samples = 0; rasterState('failed'); }
        overview(expanded);
        retryTimer = setTimeout(() => {
          if (mapHash === hash && request === null) void loadRaster(hash);
        }, 5000);
      }
      if (error.name !== 'AbortError') console.warn('Minimap refinement unavailable', error);
    } finally {
      clearTimeout(timeout);
      if (request === controller) request = null;
    }
  }

  function groupsUpdate(positions, selected = []) {
    const tracked = new Set([...groups.flatMap(group => [...group]), ...selected]);
    for (let i = 0; i < positions.length; i += 3) {
      const [id, x, y] = positions.subarray(i, i + 3);
      if (!tracked.has(id)) continue;
      if (Number.isFinite(x) && Number.isFinite(y)) groupPositions.set(id, [x, y]);
      else {
        groupPositions.delete(id);
        groups.forEach(group => group.delete(id));
      }
    }
  }

  window.aoeNavigation = {
    clearWorld(keepGroups) {
      views.reset();
      view.actors([]);
      view.minimap([]);
      alerts.clear();
      strategic.reset();
      groupTap = null;
      if (keepGroups) return;
      groups.forEach(group => group.clear());
      groupPositions.clear();
    },
    groupMembers: () => groups.reduce((count, group) => count + group.size, 0),
    groupsUpdate,
    // The first empty control group in key order 1..9, 0 (-1 when all ten hold units).
    freeGroup: () => [1, 2, 3, 4, 5, 6, 7, 8, 9, 0].find(index => groups[index].size === 0) ?? -1,
    group(action, selected, positions) {
      groupsUpdate(positions, selected);
      const index = action % 10;
      const operation = Math.floor(action / 10);
      if (operation >= 2) {
        if (operation === 2) groups[index].clear();
        for (const id of selected) if (groupPositions.has(id)) groups[index].add(id);
        const tracked = new Set(groups.flatMap(group => [...group]));
        for (const id of groupPositions.keys()) if (!tracked.has(id)) groupPositions.delete(id);
        groupTap = null;
        return [];
      }
      const members = [...groups[index]].sort((a, b) => a - b);
      const now = performance.now();
      if (members.length && groupTap?.index === index && now - groupTap.time <= 350) {
        const sum = members.reduce((sum, id) => {
          const p = groupPositions.get(id);
          return [sum[0] + p[0], sum[1] + p[1]];
        }, [0, 0]);
        pending = sum.map(value => value / members.length);
      }
      groupTap = { index, time: now };
      return members;
    },
    fog,
    bindOrders: orders.bind,
    bindFlare: flares.bind,
    flares: flares.update,
    kings: kings.update,
    // The minimap stars, and the far view's reports of the same blows.
    hits(places) { alerts.hits(places); strategic.reports.hits(places); },
    // Alerts the hierarchy names: a star only, their reports come by name.
    stars: alerts.hits,
    report: (...report) => strategic.reports.report(...report),
    actors: view.actors,
    wantsBuildings: view.wantsBuildings,
    minimap: view.minimap,
    minimapShown: view.shown,
    resources: strategic.resources,
    strategic,
    fallen: strategic.fallen,
    production: strategic.production,
    views,
    overview: () => expanded,
    fragment: () => { strategic.cameraLink(); return parseCameraFragment(location.hash); },
    map: changeMap,
    present(state) {
      if (state.length !== 11 || !Array.from(state.slice(0, 4)).every(Number.isFinite)) {
        return;
      }
      world = [Math.max(1, state[0]), Math.max(1, state[1])];
      center = [state[2], state[3]];
      views.present(state);
      const across = state[6] / (256 * state[8]), down = state[7] / (128 * state[8]);
      const ground = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([x, y]) =>
        [center[0] + x * across + y * down, center[1] - x * across + y * down]);
      view.update(world, center, ground);
      datum('worldWidth', world[0]);
      datum('worldHeight', world[1]);
      datum('cameraX', center[0]);
      datum('cameraY', center[1]);
      datum('zoom', state[8]);
      marker(primary, [state[4], state[5]]);
      const points = ground.map(point => point.map((value, axis) =>
        Math.max(0, Math.min(256, value / world[axis] * 256))).join(','));
      attribute(viewport, 'points', points.join(' '));
    },
    frame(state) {
      if (state.length !== 11 || !Array.from(state.slice(0, 4)).every(Number.isFinite)) {
        output.set([0, 0, NaN, NaN, NaN]);
        return output;
      }
      let delta = [0, 0];
      for (const key of keys) {
        const vector = direction(key);
        if (vector) delta = [delta[0] + vector[0], delta[1] + vector[1]];
      }
      const length = Math.hypot(...delta);
      const speed = 1600 * (keys.has('Shift') ? 3 : 1) * Math.max(0, Math.min(100, state[9])) / 1000 * state[10];
      output[0] = (length ? delta[0] / length * speed : 0) + panImpulse[0] * state[10];
      output[1] = (length ? delta[1] / length * speed : 0) + panImpulse[1] * state[10];
      panImpulse = [0, 0];
      output[2] = pending[0];
      output[3] = pending[1];
      pending = [NaN, NaN];
      const reveal = strategic.navigation(state);
      output[4] = NaN;
      if (reveal) {
        output[0] = output[1] = 0;
        output[2] = reveal[0]; output[3] = reveal[1]; output[4] = reveal[2];
      }
      return output;
    },
  };
}
