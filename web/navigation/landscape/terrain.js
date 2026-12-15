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
// `grey` paints land without colour (water keeps its own) for the continent view,
// where realm colours then take the relief of the ground they cover.
export function paintTerrain({ samples, cells }, grey = false) {
  if (!Number.isInteger(samples) || samples < 1 || samples > 512 || cells?.length !== samples * samples) return null;
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = samples * 2;
  const context = canvas.getContext('2d');
  if (!context) return null;
  const side = canvas.width, pixels = new Uint8ClampedArray(side * side * 4);
  for (let y = 0; y < side; y++) for (let x = 0; x < side; x++) {
    const sx = x >> 1, sy = y >> 1, cell = cells[sy * samples + sx], kind = cell & 15;
    const base = palette[kind];
    if (!base) return null;
    const shade = 1 + ((cell >> 4) - 8) * .035;
    // Canopy stippling and water glints are ink, confined to measured classes.
    const ink = kind === 2 ? ((x + y) % 3 === 0 ? .96 : 1.02)
      : kind === 12 ? (y % 2 ? .96 : 1.04) : 1;
    const at = (y * side + x) * 4;
    for (let c = 0; c < 3; c++) pixels[at + c] = base[c] * shade * ink;
    if (grey && (kind < 8 || kind > 11)) {
      const level = (pixels[at] + pixels[at + 1] + pixels[at + 2]) / 3 * .55 + 110;
      pixels[at] = pixels[at + 1] = pixels[at + 2] = level;
    }
    pixels[at + 3] = 255;
    // A fine bank only where the raster actually joins land and water.
    if (kind >= 8 && kind <= 11 && ((sx > 0 && ((cells[sy * samples + sx - 1] & 15) < 8 || (cells[sy * samples + sx - 1] & 15) > 11) && x % 2 === 0)
      || (sy > 0 && (cells[(sy - 1) * samples + sx] & 15) < 8 && y % 2 === 0))) {
      pixels[at] *= .78; pixels[at + 1] *= .85; pixels[at + 2] *= .9;
    }
  }
  context.putImageData(new ImageData(pixels, side, side), 0, 0);
  return canvas;
}
