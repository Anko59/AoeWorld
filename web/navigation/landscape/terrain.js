// One cartographic surface per authoritative AWMM raster. No generated terrain,
// height, waterways or land-use guesses. Relief is the source-derived shade.
// Full terrain colour, as before the quiet wash (#2177): the owner asked for
// less white and more colour. Snow and rock stay light but not paper-white.
export const palette = [
  [124,164,82], [185,172,111], [47,87,57], [155,124,84],
  [215,195,143], [146,140,126], [214,218,206], [180,207,209],
  [108,165,167], [54,116,142], [44,101,132], [32,74,105],
  [190,164,93], [151,166,99],
];
// The sheet of ground, as the close view numbers them, behind each land class
// of the raster.
const CLASS_SHEETS = [[0, 0], [1, 1], [3, 2], [4, 3], [5, 4], [6, 7], [12, 1], [13, 14]];
// The sheets of the server's land bytes in its order, and the class each takes
// its colour from without an art pack.
const LAND_SHEETS = [[0, 0], [1, 1], [2, 3], [3, 4], [4, 5], [7, 6], [13, 1], [14, 0], [15, 0], [16, 4], [20, 1], [21, 4], [22, 0], [23, 0]];
// A felled wood is the brown forest floor, as dark beside this palette's grass
// and soil as it is in the detailed view.
const FLOOR = [116, 92, 54];

// The colours of both views: the means of the ground sheets the close view has
// loaded (`aoeGroundColours`, by sheet), this palette where it has none.
export function groundColours() {
  const loaded = globalThis.aoeGroundColours ?? {};
  const classes = [...palette];
  for (const [kind, sheet] of CLASS_SHEETS) classes[kind] = loaded[sheet] ?? palette[kind];
  return {
    classes,
    ground: LAND_SHEETS.map(([sheet, kind]) => loaded[sheet] ?? palette[kind]),
    // Leaf litter lies in the shade of its wood.
    floor: loaded[6]?.map(channel => Math.round(channel * .84)) ?? FLOOR,
    field: loaded[17] ?? palette[12],
  };
}

// Filter the measured shade and colour together once at load time. Replicate
// the edge samples so the kernel never pulls transparency onto the map.
export function paintTerrain({ samples, cells }) {
  if (!Number.isInteger(samples) || samples < 1 || samples > 512 || cells?.length !== samples * samples) return null;
  const pad = 4, side = samples + pad * 2;
  const source = document.createElement('canvas'), { classes } = groundColours();
  source.width = source.height = side;
  const pixels = new Uint8ClampedArray(side * side * 4);
  const clamp = n => Math.max(0, Math.min(samples - 1, n - pad));
  for (let y = 0; y < side; y++) for (let x = 0; x < side; x++) {
    const cell = cells[clamp(y) * samples + clamp(x)], base = classes[cell & 15];
    if (!base) return null;
    const shade = 1 + ((cell >> 4) - 8) * .065;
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
