// One cartographic surface per authoritative AWMM raster. No generated terrain,
// height, waterways or land-use guesses. Relief is the source-derived shade.
const palette = [
  [150,168,96], [196,180,120], [78,108,62], [170,140,96],
  [222,202,150], [160,148,128], [240,236,222], [190,210,206],
  [150,192,196], [135,179,187], [96,144,162], [60,112,140],
  [205,180,110], [170,176,108],
].map(rgb => {
  // The board's quiet wash keeps 45% of the chroma over a cool paper base.
  const light = rgb[0] * .30 + rgb[1] * .59 + rgb[2] * .11;
  return rgb.map((v, i) => (v * .45 + light * .55) * .82 + (i === 2 ? 50 : 46));
});
// Filter the measured shade and colour together once at load time. Replicate
// the edge samples so the kernel never pulls transparency onto the map.
export function paintTerrain({ samples, cells }) {
  if (!Number.isInteger(samples) || samples < 1 || samples > 512 || cells?.length !== samples * samples) return null;
  const pad = 4, side = samples + pad * 2;
  const source = document.createElement('canvas');
  source.width = source.height = side;
  const pixels = new Uint8ClampedArray(side * side * 4);
  const clamp = n => Math.max(0, Math.min(samples - 1, n - pad));
  for (let y = 0; y < side; y++) for (let x = 0; x < side; x++) {
    const cell = cells[clamp(y) * samples + clamp(x)], base = palette[cell & 15];
    if (!base) return null;
    const shade = 1 + ((cell >> 4) - 8) * .045;
    const at = (y * side + x) * 4;
    for (let c = 0; c < 3; c++) pixels[at + c] = base[c] * shade;
    pixels[at + 3] = 255;
  }
  const input = source.getContext('2d');
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = samples * 2;
  const context = canvas.getContext('2d');
  if (!input || !context) return null;
  input.putImageData(new ImageData(pixels, side, side), 0, 0);
  context.filter = 'blur(0.85px)';
  context.drawImage(source, -pad * 2, -pad * 2, side * 2, side * 2);
  return canvas;
}
