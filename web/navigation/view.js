import { minimapOrderPoint, minimapProject, minimapWorldPoint } from '/minimap.js';
import { createCopy } from '/navigation/landscape/layout/copy.js';
import { initLocator } from '/navigation/minimap/locator.js';
import { initMarks, siteMarkers } from '/navigation/minimap/marks.js';

// The drawn map in page px, its letterboxing left out; null while it is hidden.
function drawnMap(bounds, stretch) {
  const edge = Math.min(bounds.width, bounds.height);
  if (!(edge > 0)) return null;
  const [width, height] = stretch ? [bounds.width, bounds.height] : [edge, edge];
  const inset = [(bounds.width - width) / 2, (bounds.height - height) / 2];
  return { width, height, stretch, inset, origin: [bounds.left + inset[0], bounds.top + inset[1]] };
}

// Terrain/fog are retained SVG images. Only their transform and the actors'
// marks change; neither zoom nor panning regenerates a world raster.
export function initMinimapView(svg, panel, jump, order, { alerts, flares, kings, pings, inspectAlert } = {}) {
  const locator = initLocator(document.getElementById('minimap-marker'));
  const drawMarks = initMarks(document.getElementById('minimap-marks'));
  let ground = null, frame = null;
  const layer = document.getElementById('minimap-view');
  const indicator = document.getElementById('minimap-zoom');
  let world = [1, 1], camera = [0, 0], revision = 0, generation = 0;
  // Building rows are shared with the strategic map.
  let sites = [];
  const actors = createCopy(), overview = createCopy();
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
  // Only an explicit diagnostic asks for a single list of displayed marks.
  function shown() {
    if (!fine()) return { records: overview.values, stride: 6 };
    if (!sites.length) return { records: actors.values, stride: 5 };
    const records = new Float64Array(actors.values.length + sites.length / 2);
    records.set(actors.values);
    let at = actors.values.length;
    siteMarkers(sites, (kind, x, y, owner, colour) => {
      records[at++] = kind; records[at++] = x; records[at++] = y; records[at++] = owner; records[at++] = colour;
    });
    return { records, stride: 5 };
  }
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
    if (fine()) drawMarks(actors.values, world, state(), frame, 5, sites);
    else drawMarks(overview.values, world, state(), frame, 6);
    pings?.draw(world, state(), frame);
    alerts?.draw(world, state(), frame);
    flares?.draw(world, state(), frame);
    kings?.draw(world, state(), frame);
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
  // only at initialization and on resize, before updating its retained marks.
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
  return { update, reset, state, shown, records: () => actors.values, revision: () => revision,
    // A complete replacement, including an empty one, survives resubscription.
    minimap(values) {
      if (!overview.take(values)) return;
      if (!fine()) { generation++; render(); }
    },
    get bytes() { return actors.values.buffer.byteLength + overview.values.buffer.byteLength; },
    sites(rows) {
      sites = rows;
      if (fine()) { generation++; render(); }
    },
    wantsBuildings: () => asked = zoom >= 4,
    actors(values) {
      const arrived = asked && !complete;
      complete = asked;
      if (!actors.take(values) && !arrived) return;
      revision++;
      if (fine()) { generation++; render(); }
    } };
}
