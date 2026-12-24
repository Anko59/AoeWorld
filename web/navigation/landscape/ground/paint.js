// Paints one square of ground from what the server counted in it: trees, water
// and rock per sample. The colour of the open land and the relief come from the
// minimap raster, so every step of detail shares one set of colours.
import { palette } from '/navigation/landscape/terrain.js';

export const SIDE = 128;
export const STRIDE = SIDE + 2;
const CELLS = STRIDE * STRIDE;
const FOREST = 2, ROCK = 5, FIRST_WATER = 8, LAST_WATER = 11;
// A felled wood is a pale clearing with stumps, unlike grass and standing trees.
export const CLEARED = [176, 148, 101];
const STUMP = [104, 74, 44];
const WATER = [palette[8], palette[10], palette[9], palette[11]];
// Texels per tile once single trees can be told apart.
export const TEXELS = 4;

const wet = kind => kind >= FIRST_WATER && kind <= LAST_WATER;

// The open land under forests and water, from the nearest open sample: a tree
// or a river is then drawn exactly where it stands.
export function openLand({ samples, cells }) {
  const kinds = new Int8Array(samples * samples).fill(-1), queue = [];
  for (let i = 0; i < kinds.length; i++) {
    const kind = cells[i] & 15;
    if (kind !== FOREST && !wet(kind)) { kinds[i] = kind; queue.push(i); }
  }
  for (let head = 0; head < queue.length; head++) {
    const at = queue[head], x = at % samples;
    for (const next of [x > 0 ? at - 1 : -1, x + 1 < samples ? at + 1 : -1, at - samples, at + samples]) {
      if (next >= 0 && next < kinds.length && kinds[next] < 0) { kinds[next] = kinds[at]; queue.push(next); }
    }
  }
  const values = new Float32Array(samples * samples * 4);
  for (let i = 0; i < kinds.length; i++) {
    const colour = palette[Math.max(0, kinds[i])];
    values.set(colour, i * 4);
    values[i * 4 + 3] = 1 + ((cells[i] >> 4) - 8) * .065;
  }
  return { samples, values };
}

// Red, green, blue and light at a tile position, between four raster samples.
// The square raster lies over a map of `width` by `height` tiles.
function landAt({ samples, values }, [width, height], x, y, out) {
  const u = Math.max(0, Math.min(samples - 1, x / width * samples - .5));
  const v = Math.max(0, Math.min(samples - 1, y / height * samples - .5));
  const x0 = Math.floor(u), y0 = Math.floor(v), fx = u - x0, fy = v - y0;
  const a = (y0 * samples + x0) * 4, b = a + (x0 + 1 < samples ? 4 : 0);
  const down = y0 + 1 < samples ? samples * 4 : 0;
  for (let c = 0; c < 4; c++) {
    const top = values[a + c] * (1 - fx) + values[b + c] * fx;
    out[c] = top * (1 - fy) + (values[a + down + c] * (1 - fx) + values[b + down + c] * fx) * fy;
  }
}

const mix = (out, colour, share) => { for (let c = 0; c < 3; c++) out[c] += (colour[c] - out[c]) * share; };
const noise = (x, y) => { const n = Math.imul(x, 374761393) ^ Math.imul(y, 668265263); return (Math.imul(n ^ n >>> 13, 1274126177) >>> 0) / 4294967296; };

// How much of a sample shows as rock. A boulder on open land covers a part of
// its tile only; a tile among other rock is all rock.
function rockAt(data, at) {
  const share = data[CELLS * 2 + at];
  if (!share) return 0;
  let around = 0;
  for (const next of [at - 1, at + 1, at - STRIDE, at + STRIDE]) around += data[CELLS * 2 + next] || 0;
  return share / 255 * (.3 + .7 * Math.min(1, around / 510));
}

// One texel per sample, the border included.
function paintSamples(square, land, felled, pixels) {
  const { level, x, y, data, sides } = square, size = 2 ** level, out = [0, 0, 0, 0];
  for (let at = 0; at < CELLS; at++) {
    const share = data[at];
    if (share === 255) continue;
    const sx = at % STRIDE - 1, sy = Math.floor(at / STRIDE) - 1;
    landAt(land, sides, (x * SIDE + sx + .5) * size, (y * SIDE + sy + .5) * size, out);
    const trees = share / 254, gone = Math.min(trees, felled[at] / (size * size));
    mix(out, palette[ROCK], rockAt(data, at) * .8);
    mix(out, CLEARED, Math.min(1, gone * 1.4) * .9);
    mix(out, palette[FOREST], (trees - gone) ** .75 * .96);
    const water = data[CELLS + at];
    // A narrow river keeps some colour in a wide sample.
    if (water & 63) mix(out, WATER[water >> 6], ((water & 63) / 63) ** .6);
    for (let c = 0; c < 3; c++) pixels[at * 4 + c] = out[c] * out[3];
    pixels[at * 4 + 3] = 255;
  }
}

// `TEXELS` texels per tile: round shores and single crowns or stumps.
function paintTiles(square, land, felled, pixels) {
  const { x, y, data, sides } = square, wide = STRIDE * TEXELS, out = [0, 0, 0, 0];
  const share = (sx, sy) => {
    const at = Math.max(0, Math.min(STRIDE - 1, sy)) * STRIDE + Math.max(0, Math.min(STRIDE - 1, sx));
    return (data[CELLS + at] & 63) / 63;
  };
  const height = new Float32Array(wide * wide);
  for (let ty = 0; ty < wide; ty++) for (let tx = 0; tx < wide; tx++) {
    const sx = Math.floor(tx / TEXELS), sy = Math.floor(ty / TEXELS), at = sy * STRIDE + sx;
    if (data[at] === 255) continue;
    const u = (tx + .5) / TEXELS - .5, v = (ty + .5) / TEXELS - .5;
    const x0 = Math.floor(u), y0 = Math.floor(v), fx = u - x0, fy = v - y0;
    landAt(land, sides, x * SIDE + u - .5, y * SIDE + v - .5, out);
    const rock = rockAt(data, at);
    if (rock > .5) mix(out, palette[ROCK], rock * .85);
    if (felled[at] && data[at]) mix(out, CLEARED, .8);
    const water = (share(x0, y0) * (1 - fx) + share(x0 + 1, y0) * fx) * (1 - fy)
      + (share(x0, y0 + 1) * (1 - fx) + share(x0 + 1, y0 + 1) * fx) * fy;
    if (water > .28) {
      const kinds = [at, at + 1, at - 1, at + STRIDE, at - STRIDE].find(i => data[CELLS + i] & 63);
      mix(out, palette[4], Math.min(1, (water - .28) * 6) * .7);
      mix(out, WATER[(data[CELLS + (kinds ?? at)] ?? 0) >> 6], Math.max(0, Math.min(1, (water - .42) * 8)));
      height[ty * wide + tx] = water > .5 ? 9 : 0;
    }
    const light = out[3] * (.97 + .06 * noise(tx + x * 512, ty + y * 512)), p = (ty * wide + tx) * 4;
    for (let c = 0; c < 3; c++) pixels[p + c] = out[c] * light;
    pixels[p + 3] = 255;
  }
  for (let at = 0; at < CELLS; at++) {
    const rock = rockAt(data, at), boulder = !data[at] && rock > 0 && rock <= .5;
    if (!boulder && !data[at] || data[at] === 255) continue;
    const sx = at % STRIDE, sy = Math.floor(at / STRIDE);
    const chance = noise(sx + x * SIDE, sy + y * SIDE), other = noise(sy + y * SIDE, sx + x * SIDE + 7);
    const cx = (sx + .5 + (chance - .5) * .4) * TEXELS, cy = (sy + .5 + (other - .5) * .4) * TEXELS;
    const gone = felled[at] > 0, radius = boulder ? (.32 + chance * .12) * TEXELS : gone ? .8 : (.62 + chance * .22) * TEXELS;
    const tone = .86 + other * .3;
    for (let ty = Math.max(0, Math.floor(cy - radius)); ty < Math.min(wide, cy + radius); ty++) {
      for (let tx = Math.max(0, Math.floor(cx - radius)); tx < Math.min(wide, cx + radius); tx++) {
        const dx = (tx + .5 - cx) / radius, dy = (ty + .5 - cy) / radius, rise = 1 - dx * dx - dy * dy;
        const t = ty * wide + tx;
        if (rise <= 0 || rise + chance * .2 <= height[t] || !pixels[t * 4 + 3]) continue;
        height[t] = rise + chance * .2;
        const light = gone ? 1 : tone * (.78 + rise * .34 - (dx + dy) * .22);
        const colour = boulder ? palette[ROCK] : gone ? STUMP : palette[FOREST];
        for (let c = 0; c < 3; c++) pixels[t * 4 + c] = colour[c] * light;
      }
    }
  }
}

// `felled` counts the felled tiles of each sample.
export function paintSquare(square, land, felled) {
  const wide = STRIDE * (square.tiles ? TEXELS : 1);
  const pixels = new Uint8ClampedArray(wide * wide * 4);
  (square.tiles ? paintTiles : paintSamples)(square, land, felled, pixels);
  const canvas = square.canvas ?? document.createElement('canvas');
  if (canvas.width !== wide) canvas.width = canvas.height = wide;
  canvas.getContext('2d').putImageData(new ImageData(pixels, wide, wide), 0, 0);
  return canvas;
}
