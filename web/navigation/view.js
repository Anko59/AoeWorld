import { aggregateActors, actorColour, minimapOrderPoint, minimapProject, minimapWorldPoint } from '/minimap.js';
import { initLocator } from '/navigation/minimap/locator.js';
import { initMarks } from '/navigation/minimap/marks.js';

// These lists hold a number for every man and building known: no callbacks.
function same(a, b) {
  if (a.length !== b.length) return false;
  for (let at = 0; at < a.length; at++) if (a[at] !== b[at]) return false;
  return true;
}

// The drawn map in page px, its letterboxing left out; null while it is hidden.
function drawnMap(bounds, stretch) {
  const edge = Math.min(bounds.width, bounds.height);
  if (!(edge > 0)) return null;
  const [width, height] = stretch ? [bounds.width, bounds.height] : [edge, edge];
  const inset = [(bounds.width - width) / 2, (bounds.height - height) / 2];
  return { width, height, stretch, inset, origin: [bounds.left + inset[0], bounds.top + inset[1]] };
}

// Terrain/fog are retained SVG images. Only their transform and occupied actor
// pixels change; neither zoom nor panning regenerates a world raster.
export function initMinimapView(svg, panel, jump, order, { alerts, flares, pings, inspectAlert } = {}) {
  const locator = initLocator(document.getElementById('minimap-marker'));
  const drawMarks = initMarks(document.getElementById('minimap-marks'));
  let ground = null, frame = null;
  const layer = document.getElementById('minimap-view');
  const entities = document.getElementById('minimap-entities');
  const indicator = document.getElementById('minimap-zoom');
  const nodes = new Map();
  let world = [1, 1], camera = [0, 0], actors = [], revision = 0;
  let overview = [], generation = 0;
  let zoom = 1, center = [.5, .5], follow = true, dragging = null;
  let signature = '', side = 1;
  const state = () => ({ zoom, center });
  function attribute(node, key, value) {
    value = String(value);
    if (node.getAttribute(key) !== value) node.setAttribute(key, value);
  }
  // Single buildings show from this zoom on. The actor stream leaves them out
  // below it, so the coarse cells stay until a stream with buildings arrives.
  let asked = true, complete = true;
  const fine = () => zoom >= 4 && complete;
  function render() {
    locator.draw(ground, world, state());
    const next = [world, center, zoom, side, generation, frame?.width, frame?.height, frame?.inset].flat().join(',');
    if (signature === next) return;
    signature = next;
    const p = minimapProject(center, world);
    attribute(layer, 'transform', `translate(128 128) scale(${zoom}) translate(${-p[0]} ${-p[1]})`);
    attribute(panel, 'data-minimap-zoom', zoom);
    const label = `${Number(zoom.toFixed(1))}×`;
    if (indicator.textContent !== label) indicator.textContent = label;
    const live = new Set();
    const [dots, stride] = fine() ? [actors, 5] : [overview, 6];
    for (const pixel of aggregateActors(dots, world, state(), side, stride)) {
      live.add(pixel.key);
      let node = nodes.get(pixel.key);
      if (!node) {
        node = document.createElementNS(svg.namespaceURI, 'rect');
        entities.append(node);
        nodes.set(pixel.key, node);
      }
      const scale = 256 / side;
      const values = { x: (pixel.x - pixel.size / 2) * scale, y: (pixel.y - pixel.size / 2) * scale,
        width: pixel.size * scale, height: pixel.size * scale, fill: actorColour(pixel.colour),
        'data-player': pixel.owner, 'data-count': pixel.count,
        'data-units': pixel.units, 'data-buildings': pixel.buildings,
        class: pixel.buildings ? 'minimap-building' : 'minimap-unit' };
      for (const [key, value] of Object.entries(values)) attribute(node, key, value);
    }
    for (const [key, node] of nodes) if (!live.has(key)) { node.remove(); nodes.delete(key); }
    drawMarks(dots, world, state(), frame, stride);
    pings?.draw(world, state(), frame);
    alerts?.draw(world, state(), frame);
    flares?.draw(world, state(), frame);
  }
  function reset() { zoom = 1; follow = true; update(world, camera); }
  // `seen`: the four unclamped ground corners of the screen, null for none.
  function update(size, position, seen = ground) {
    world = size; camera = position; ground = seen;
    if (follow) center = zoom === 1 ? world.map(v => v / 2) : [...camera];
    render();
  }
  svg.addEventListener('wheel', event => {
    event.preventDefault();
    const delta = event.deltaY * (event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? side : 1);
    if (!Number.isFinite(delta)) return;
    zoom = Math.max(1, Math.min(1024, zoom * Math.exp(-delta * .0015)));
    if (zoom === 1) follow = true;
    update(world, camera);
  }, { passive: false });
  svg.addEventListener('pointerdown', event => {
    if (event.button !== 0 && event.button !== 2) return;
    event.preventDefault();
    const point = minimapOrderPoint(svg.getBoundingClientRect(), event.clientX, event.clientY, world, state(), svg.getAttribute('preserveAspectRatio') === 'none');
    if (order?.(point, event) || event.button === 2) return;
    dragging = { id: event.pointerId, x: event.clientX, y: event.clientY, center: [...center], moved: false };
    svg.setPointerCapture(event.pointerId);
  });
  svg.addEventListener('pointermove', event => {
    if (dragging?.id !== event.pointerId) return;
    const bounds = svg.getBoundingClientRect(), stretched = svg.getAttribute('preserveAspectRatio') === 'none';
    const dx = (event.clientX - dragging.x) / (stretched ? bounds.width : side) / zoom;
    const dy = (event.clientY - dragging.y) / (stretched ? bounds.height : side) / zoom;
    if (Math.hypot(event.clientX - dragging.x, event.clientY - dragging.y) <= 4 && !dragging.moved) return;
    dragging.moved = true; follow = false;
    center = [dragging.center[0] - (dx + dy) * world[0], dragging.center[1] - (dy - dx) * world[1]]
      .map((v, i) => Math.max(0, Math.min(world[i] - 1, v)));
    render();
  });
  // The exact place of a star under the pointer, else the land there.
  function clicked({ clientX, clientY }) {
    const bounds = svg.getBoundingClientRect(), stretched = svg.getAttribute('preserveAspectRatio') === 'none';
    const map = drawnMap(bounds, stretched);
    const alert = map && alerts?.at(clientX - map.origin[0], clientY - map.origin[1]);
    if (alert) {
      inspectAlert?.(...alert);
      return alert;
    }
    return minimapWorldPoint(bounds, clientX, clientY, world, state(), stretched);
  }
  svg.addEventListener('pointerup', event => {
    if (dragging?.id !== event.pointerId) return;
    if (!dragging.moved) jump(clicked(event));
    dragging = null;
    svg.releasePointerCapture(event.pointerId);
  });
  svg.addEventListener('contextmenu', event => event.preventDefault());
  const cancel = () => { dragging = null; };
  for (const name of ['pointercancel', 'lostpointercapture']) svg.addEventListener(name, cancel);
  window.addEventListener('blur', cancel);
  indicator.addEventListener('click', reset);
  // Actor and camera updates follow HUD writes. Reading layout there forces a
  // document-wide flush even when the minimap has not changed size. Measure
  // only at initialization and on resize, before updating its retained dots.
  function resize() {
    const bounds = svg.getBoundingClientRect();
    side = Math.max(1, Math.floor(Math.min(bounds.width, bounds.height)));
    frame = drawnMap(bounds, svg.getAttribute('preserveAspectRatio') === 'none');
    locator.place(frame);
    render();
  }
  new ResizeObserver(resize).observe(svg);
  // A CSS zoom of the menu keeps the map's own size, so no observer need fire.
  window.addEventListener('resize', resize);
  resize();
  return { update, reset, state, records: () => actors, revision: () => revision,
    // A complete replacement, including an empty one, survives resubscription.
    minimap(values) {
      if (same(values, overview)) return;
      overview = new Float64Array(values);
      if (!fine()) { generation++; render(); }
    },
    wantsBuildings: () => asked = zoom >= 4,
    actors(values) {
      const arrived = asked && !complete;
      complete = asked;
      if (!arrived && same(values, actors)) return;
      // Own a bulk copy: the incoming typed view belongs to WASM and may be
      // overwritten or detached as soon as this callback returns.
      actors = new Float64Array(values); revision++;
      if (fine()) { generation++; render(); }
    } };
}
