import { initKnownLand } from '/navigation/minimap/known.js';

// One strategic raster and fixed working buffers, independent of explored area.
// The mask is kept for its readers and never shown: the known land is, and the
// plain terrain image only while the fog is off.
export function initFogMap(svg) {
  const layer = document.createElementNS('http://www.w3.org/2000/svg', 'foreignObject');
  layer.id = 'minimap-fog';
  for (const name of ['width', 'height']) layer.setAttribute(name, '256');
  layer.setAttribute('pointer-events', 'none');
  layer.style.visibility = 'hidden';
  const terrain = document.getElementById('minimap-terrain');
  terrain.after(layer);
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 256;
  canvas.style.display = 'block';
  layer.append(canvas);
  const context = canvas.getContext('2d');
  const data = context?.createImageData(256, 256);
  const known = initKnownLand(terrain, data?.data);
  const previous = new Uint32Array(65536);
  let previousLength = -1, previousDisabled = null;
  layer.setAttribute('data-working-bytes', String(previous.byteLength + (data?.data.byteLength ?? 0)));
  const draw = (disabled, pixels) => {
    if (pixels.length > previous.length) return;
    if (previousDisabled === disabled && previousLength === pixels.length
      && pixels.every((value, index) => value === previous[index])) return;
    previous.set(pixels);
    previousLength = pixels.length;
    previousDisabled = disabled;
    draw.disabled = disabled;
    draw.revision++;
    layer.style.display = disabled ? 'none' : '';
    terrain.style.visibility = disabled ? '' : 'hidden';
    known.fogged(disabled);
    svg.dataset.fog = disabled ? 'disabled' : 'enabled';
    let ground = 0;
    for (const pixel of pixels) ground = Math.imul(ground, 31) + (pixel & 65535) + 1 | 0;
    draw.ground = disabled ? 'all' : ground;
    if (disabled || !context || !data) return;
    for (let at = 3; at < data.data.length; at += 4) data.data[at] = 255;
    for (const pixel of pixels) data.data[(pixel & 65535) * 4 + 3] = pixel >>> 16 === 2 ? 0 : 140;
    context.putImageData(data, 0, 0);
  };
  draw.canvas = canvas;
  draw.land = known.land;
  draw.explored = (x, y) => draw.disabled || (x >= 0 && x < 1 && y >= 0 && y < 1
    && data?.data[(Math.floor(y * 256) * 256 + Math.floor(x * 256)) * 4 + 3] < 255);
  draw.revision = 0;
  // Changes only with the explored ground, not when men come in or out of sight.
  draw.ground = 0;
  draw.disabled = false;
  draw(false, []);
  draw.land(null);
  return draw;
}
