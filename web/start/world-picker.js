const width = 720;
const height = 360;
const metersPerDegree = 111_195;
const radians = Math.PI / 180;
const minSide = 250;
export const wholeWorldSide = 20_000_000;
export const isWholeWorld = side => side >= wholeWorldSide;
const clamp = (value, min, max) => Math.max(min, Math.min(max, value));
const wrap = degrees => ((degrees + 180) % 360 + 360) % 360 - 180;
const corners = [['nw', -1, -1], ['ne', 1, -1], ['se', 1, 1], ['sw', -1, 1]];

export function worldPickerView() {
  return `
    <div class="locator-layout">
      <svg id="world-picker" viewBox="0 0 720 360" tabindex="0" role="group"
           aria-label="World map" aria-describedby="world-picker-help">
        <defs>
          <pattern id="locator-grid" width="30" height="30" patternUnits="userSpaceOnUse">
            <path d="M0 30V0H30" fill="none" stroke="#ffffff33" stroke-width=".25"/>
          </pattern>
          <g id="locator-world">
            <image href="/locator/world-land.svg" width="360" height="180"/>
            <rect width="360" height="180" fill="url(#locator-grid)"/>
          </g>
        </defs>
        <g id="locator-backdrop" aria-hidden="true">
          <use href="#locator-world" x="-540" y="-90"/>
          <use href="#locator-world" x="-180" y="-90"/>
          <use href="#locator-world" x="180" y="-90"/>
        </g>
        <path id="world-selection-box" class="locator-selection"/>
        <path id="world-selection-footprint" class="locator-selection"/>
        <circle id="world-selection-center" r="8"/>
        ${corners.map(([name]) => `<rect class="locator-corner" data-corner="${name}" width="15" height="15" rx="2"/>`).join('')}
      </svg>
      <div class="locator-details">
        <div class="locator-tools">
          <button type="button" id="locator-world-view">World view</button>
          <button type="button" id="locator-zoom-out" aria-label="Zoom out">−</button>
          <button type="button" id="locator-zoom-in" aria-label="Zoom in">+</button>
        </div>
        <output id="skirmish-estimate" aria-live="polite"><span id="map-tiles"></span><span id="map-crossing"></span><span id="enemy-distance"></span><span id="map-estimate-note"></span></output>
        <small id="world-picker-help">Click to place, drag to move, or pull a corner to resize. Arrow keys move. Shift and arrows resize.</small>
      </div>
    </div>`;
}

export function createWorldPicker(el, changed) {
  const map = el('world-picker');
  const box = el('world-selection-box');
  const outline = el('world-selection-footprint');
  const center = el('world-selection-center');
  const size = el('start-size');
  const latitude = el('start-latitude');
  const longitude = el('start-longitude');
  const customSize = new Option('', '');
  const handles = corners.map(([name, east, south]) => ({
    element: map.querySelector(`[data-corner="${name}"]`), east, south,
  }));
  let span, viewLon, viewY, points, drag;
  let effectiveSide;

  const longitudeScale = lat => Math.cos(lat * radians);
  const magnification = () => width / span;
  const selection = () => ({ lat: Number(latitude.value), lon: Number(longitude.value), side: Math.round(Number(size.value) * 1000) });
  function normalized({ lat, lon, side }) {
    side = Math.max(minSide, Math.round(side));
    if (isWholeWorld(side)) return { lat: 0, lon: 0, side };
    const half = side / (2 * metersPerDegree);
    const limit = 90 - half - 0.05;
    return {
      lat: Math.round(clamp(lat, -limit, limit) * 1e7) / 1e7,
      lon: wrap(Math.round(lon * 1e7) / 1e7).toFixed(7),
      side,
    };
  }

  function xy(lon, lat) {
    return [width / 2 + wrap(lon - viewLon) * magnification(), height / 2 + (-lat - viewY) * magnification()];
  }
  function path(copies) {
    return copies.map(vertices => `M${vertices.map(point => point.join(',')).join('L')}Z`).join('');
  }
  function draw() {
    const { lat, lon, side } = selection();
    const scale = magnification();
    const [x, y] = xy(lon, lat);
    const wholeWorld = isWholeWorld(side);
    el('locator-zoom-out').disabled = wholeWorld;
    el('locator-zoom-in').disabled = wholeWorld;
    const halfHeight = (effectiveSide ?? side) / (2 * metersPerDegree) * scale;
    const halfWidth = halfHeight / longitudeScale(lat);
    el('locator-backdrop').setAttribute('transform',
      `translate(${width / 2 - viewLon * scale} ${height / 2 - viewY * scale}) scale(${scale})`);
    const rectangle = corners.map(([, east, south]) => [x + east * halfWidth, y + south * halfHeight]);
    const wrapped = vertices => [-1, 0, 1].map(copy =>
      vertices.map(([px, py]) => [px + copy * 360 * scale, py]));
    box.setAttribute('d', wholeWorld ? path([[[0, 0], [width, 0], [width, height], [0, height]]]) : path(wrapped(rectangle)));
    center.style.display = wholeWorld ? 'none' : '';
    box.classList.toggle('locator-guide', !!points && !wholeWorld);
    let projected;
    if (points && !wholeWorld) {
      projected = points.map(point => [
        x + wrap(point.longitude_e7 / 1e7 - lon) * scale,
        xy(lon, point.latitude_e7 / 1e7)[1],
      ]);
    }
    outline.setAttribute('d', projected ? path(wrapped(projected)) : '');
    center.setAttribute('cx', x);
    center.setAttribute('cy', y);
    handles.forEach(({ element }, i) => {
      const [px, py] = projected?.[i * (projected.length - 1) / 4] ?? rectangle[i];
      element.setAttribute('x', px - 7.5);
      element.setAttribute('y', py - 7.5);
      element.style.display = wholeWorld || halfHeight < 17 || halfWidth < 17 ? 'none' : '';
    });
  }

  function frame(nextSpan) {
    const { lon, lat } = selection();
    span = clamp(nextSpan, 0.012, 360);
    viewLon = span === 360 ? 0 : lon;
    viewY = clamp(-lat, -90 + span / 4, 90 - span / 4);
    draw();
  }
  function fit() {
    const { lat, side } = selection();
    if (isWholeWorld(side)) { frame(360); return; }
    frame(side / metersPerDegree * Math.max(6, 2 / longitudeScale(lat)));
  }
  function write({ lat, lon, side }) {
    latitude.value = Number(lat);
    longitude.value = Number(lon);
    const km = String(side / 1000);
    customSize.remove();
    if (![...size.options].some(option => option.value === km)) {
      customSize.value = km;
      customSize.text = `${Number(km).toLocaleString(undefined, { maximumFractionDigits: 3 })} km square`;
      size.add(customSize);
    }
    size.value = km;
  }
  function edit(next) {
    const wasWholeWorld = isWholeWorld(selection().side);
    const selected = normalized(next);
    write(selected);
    points = effectiveSide = null;
    if (wasWholeWorld !== isWholeWorld(selected.side)) fit();
    else draw();
    changed();
  }
  function pointer(event) {
    const bounds = map.getBoundingClientRect();
    return [(event.clientX - bounds.left) / bounds.width * width,
      (event.clientY - bounds.top) / bounds.height * height];
  }
  map.addEventListener('pointerdown', event => {
    if (event.button !== 0 || drag || isWholeWorld(selection().side)) return;
    const [x, y] = pointer(event);
    const handle = handles.find(({ element }) => event.target === element);
    if (!handle && ![box, outline, center].includes(event.target)) {
      edit({ ...selection(), lon: viewLon + (x - width / 2) / magnification(),
        lat: -viewY - (y - height / 2) / magnification() });
    }
    drag = { id: event.pointerId, x, y, initial: selection(), handle };
    map.setPointerCapture(event.pointerId);
    map.focus({ preventScroll: true });
  });
  map.addEventListener('pointermove', event => {
    if (event.pointerId !== drag?.id) return;
    const [x, y] = pointer(event);
    const dx = (x - drag.x) / magnification();
    const dy = (y - drag.y) / magnification();
    const { lat, lon, side } = drag.initial;
    if (!drag.handle) {
      edit({ lat: lat - dy, lon: lon + dx, side });
      return;
    }
    const { east, south } = drag.handle;
    // Project the gesture onto the local ground diagonal. Move the centre
    // by half the change so the opposing corner stays put in this local plane.
    const cos = longitudeScale(lat);
    const delta = (dx * east * cos + dy * south) * metersPerDegree / 2;
    const nextSide = Math.max(side + delta, minSide);
    const halfDelta = (nextSide - side) / (2 * metersPerDegree);
    edit({ lat: lat - south * halfDelta, lon: lon + east * halfDelta / cos, side: nextSide });
  });
  map.addEventListener('lostpointercapture', () => { drag = null; });
  map.addEventListener('keydown', event => {
    const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[event.key];
    const { lat, lon, side } = selection();
    if (!step || (isWholeWorld(side) && !event.shiftKey)) return;
    event.preventDefault();
    event.stopPropagation();
    const [east, north] = step;
    if (event.shiftKey) edit({ lat, lon, side: side * (east + north > 0 ? 1.1 : 1 / 1.1) });
    else edit({ lat: lat + north * span / 100, lon: lon + east * span / 100, side });
  });
  el('locator-world-view').addEventListener('click', () => frame(360));
  el('locator-zoom-out').addEventListener('click', () => frame(span * 2));
  el('locator-zoom-in').addEventListener('click', () => frame(span / 2));
  return {
    place(lat, lon, km) {
      if (![lat, lon, km].every(Number.isFinite) || km <= 0) return;
      write(normalized({ lat, lon, side: km * 1000 }));
      points = effectiveSide = null;
      fit();
    },
    preview(side, boundary) {
      effectiveSide = side;
      points = boundary;
      draw();
    },
    fit,
  };
}
