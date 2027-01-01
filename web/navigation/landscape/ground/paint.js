// Paints one square of ground from what the server counted in it: trees, water
// and rock per sample, and in close squares the sheet of ground. Relief and the
// land of wide squares come from the minimap raster.
import { groundColours, palette } from '/navigation/landscape/terrain.js';

export const SIDE = 128;
export const STRIDE = SIDE + 2;
const CELLS = STRIDE * STRIDE;
// The sheets of open land after the three counts, one per two by two samples,
// in squares of up to four tiles a sample. Its high four bits are the light on
// the ridges of a high range, 1 to 15, or 0 where the raster's light holds.
export const LAND_STRIDE = SIDE / 2 + 2;
export const bytesOf = level => CELLS * 3 + (level <= 2 ? LAND_STRIDE * LAND_STRIDE : 0);
const FOREST = 2, ROCK = 5, SNOW = 6, FIRST_WATER = 8, LAST_WATER = 11;
const STUMP = [72, 52, 32], STUMPS = 1 / 6;
const WATER = [palette[8], palette[10], palette[9], palette[11]];
// Texels per tile once single trees can be told apart.
export const TEXELS = 4;

const lightOf = shade => 1 + (shade - 8) * .065;
const wet = kind => kind >= FIRST_WATER && kind <= LAST_WATER;

// The open land under forests and water, from the nearest open sample: a tree
// or a river is then drawn exactly where it stands.
// The colours travel with it, to the painter's thread too.
export function openLand({ samples, cells }) {
  const colours = groundColours();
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
    const colour = colours.classes[Math.max(0, kinds[i])];
    values.set(colour, i * 4);
    values[i * 4 + 3] = lightOf(cells[i] >> 4);
  }
  return { samples, values, colours };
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
const within = value => Math.max(0, Math.min(1, value));
const noise = (x, y) => { const n = Math.imul(x, 374761393) ^ Math.imul(y, 668265263); return (Math.imul(n ^ n >>> 13, 1274126177) >>> 0) / 4294967296; };

// How much of a sample shows as rock. A boulder on open land covers a part of
// its tile only; a tile among other rock is all rock.
function rockAt(data, at) {
  const share = data[CELLS * 2 + at] & 127;
  if (!share) return 0;
  let around = 0;
  for (const next of [at - 1, at + 1, at - STRIDE, at + STRIDE]) around += data[CELLS * 2 + next] & 127;
  return share / 127 * (.3 + .7 * Math.min(1, around / 254));
}

// Rock as a height: its share around each sample, so that a wide patch rises
// to its middle and a mountain has a bright and a dark side.
function rockHeights(data, reach) {
  const heights = new Float32Array(CELLS);
  for (let at = 0; at < CELLS; at++) {
    const share = data[CELLS * 2 + at] & 127;
    if (!share || data[at] === 255) continue;
    const x = at % STRIDE, y = Math.floor(at / STRIDE);
    for (let sy = Math.max(0, y - reach); sy <= Math.min(STRIDE - 1, y + reach); sy++) {
      for (let sx = Math.max(0, x - reach); sx <= Math.min(STRIDE - 1, x + reach); sx++) heights[sy * STRIDE + sx] += share / 127;
    }
  }
  // At the edge of a square only the samples it holds count, so that flat rock
  // is lit alike in all squares.
  const held = i => Math.min(STRIDE - 1, i + reach) - Math.max(0, i - reach) + 1;
  return heights.map((sum, at) => sum / (held(at % STRIDE) * held(Math.floor(at / STRIDE))));
}

// A cliff has a raised rim and a shaded face. Look one sample down
// the screen diagonal for the rim behind the face. The square carries
// that one-sample border, so a wall crossing a seam keeps its light.
function walls({ x, y, data, tiles }, pixels, stone) {
  const scale = tiles ? TEXELS : 1, wide = STRIDE * scale;
  const rock = CELLS * 2;
  for (let sy = 1; sy <= SIDE; sy++) for (let sx = 1; sx <= SIDE; sx++) {
    const at = sy * STRIDE + sx;
    if (!(data[rock + at] & 128)) {
      // A one-sample wall has no room for both tones. Catch the light
      // on its uphill edge without painting over a stream or a pass.
      if (!tiles && (data[rock + at + STRIDE + 1] & 128) && !(data[CELLS + at] & 63) && data[at] !== 255) {
        for (let c = 0; c < 3; c++) pixels[at * 4 + c] += (255 - pixels[at * 4 + c]) * .32;
      }
      continue;
    }
    const dry = 1 - ((data[CELLS + at] & 63) / 63) ** .6;
    const east = data[rock + at + 1] & 128, south = data[rock + at + STRIDE] & 128;
    const front = !(data[rock + at + STRIDE + 1] & 128);
    const grain = noise(x * SIDE + sx, y * SIDE + sy);
    const light = front ? (east ? .62 : .39) + grain * .22 : .93 + grain * .22;
    for (let v = 0; v < scale; v++) for (let u = 0; u < scale; u++) {
      const i = ((sy * scale + v) * wide + sx * scale + u) * 4;
      const along = east ? u : v;
      const down = east ? v : south ? u : (u + v) / 2;
      const seam = noise((x * SIDE + sx) * scale + along, y * SIDE + sy);
      const lip = tiles && front && down < .5 + seam * .65;
      const shade = lip ? 1.32 : light * (.87 + seam * .26);
      for (let c = 0; c < 3; c++) {
        const base = pixels[i + c];
        pixels[i + c] = base + (stone[c] * shade - base) * dry * (front ? 1 : .55);
      }
    }
  }
}

// The colour of rock on this land, lit from the north-west like the relief.
// Among snow, snow lies on it.
const face = [0, 0, 0];
function rockFace(heights, at, land, classes) {
  const x = at % STRIDE, right = x + 1 < STRIDE ? at + 1 : at, left = x ? at - 1 : at;
  const rise = heights[right] + (heights[at + STRIDE] ?? heights[at]) - heights[left] - (heights[at - STRIDE] ?? heights[at]);
  // Only snow is bright in every channel.
  const snow = within((Math.min(land[0], land[1], land[2]) - 160) / 40), light = 1 + Math.max(-.45, Math.min(.35, rise * .55));
  for (let c = 0; c < 3; c++) face[c] = (classes[ROCK][c] + (classes[SNOW][c] - classes[ROCK][c]) * snow * .6) * light;
  return face;
}

// The open land under each sample: red, green, blue and light. Close squares
// bring its kind in every second sample; under trees and water, and where the
// raster is as fine, it is the raster's.
function landOf({ level, x, y, data, sides }, land) {
  const size = 2 ** level, values = new Float32Array(CELLS * 4), out = [0, 0, 0, 0], colour = [0, 0, 0];
  const finer = data.length > CELLS * 3 && Math.max(...sides) / land.samples > size * 2;
  for (let at = 0; at < CELLS; at++) {
    const sx = at % STRIDE - 1, sy = Math.floor(at / STRIDE) - 1;
    landAt(land, sides, (x * SIDE + sx + .5) * size, (y * SIDE + sy + .5) * size, out);
    if (finer) {
      const u = (sx + 1.5) / 2, v = (sy + 1.5) / 2, x0 = Math.floor(u), y0 = Math.floor(v);
      let known = 0, lit = 0, light = 0;
      colour.fill(0);
      for (let corner = 0; corner < 4; corner++) {
        const dx = corner & 1, dy = corner >> 1;
        const cell = data[CELLS * 3 + (y0 + dy) * LAND_STRIDE + x0 + dx], kind = cell & 15, ridge = cell >> 4;
        const weight = (dx ? u - x0 : 1 - u + x0) * (dy ? v - y0 : 1 - v + y0);
        if (ridge) { lit += weight; light += lightOf(ridge) * weight; }
        if (!kind) continue;
        known += weight;
        for (let c = 0; c < 3; c++) colour[c] += land.colours.ground[kind - 1][c] * weight;
      }
      // What the four do not say stays as it was.
      for (let c = 0; c < 3; c++) out[c] = out[c] * (1 - known) + colour[c];
      out[3] = out[3] * (1 - lit) + light;
    }
    values.set(out, at * 4);
  }
  return values;
}

// One texel per sample, the border included.
function paintSamples({ level, data }, open, { felled, planted, sown }, { classes, floor, field }, pixels) {
  const heights = rockHeights(data, level ? 1 : 2), tiles = 4 ** level, out = [0, 0, 0];
  for (let at = 0; at < CELLS; at++) {
    if (data[at] === 255) continue;
    for (let c = 0; c < 3; c++) out[c] = open[at * 4 + c];
    const trees = Math.min(1, data[at] / 254 + planted[at] / tiles), gone = Math.min(trees, felled[at] / tiles);
    const rock = rockAt(data, at);
    if (rock) mix(out, rockFace(heights, at, out, classes), rock * .8);
    mix(out, field, Math.min(1, sown[at] / tiles));
    // The floor of a wood, then as much of it as its crowns cover.
    mix(out, floor, Math.min(1, trees * 1.4) * .9);
    mix(out, palette[FOREST], (trees - gone) ** .75 * .7);
    const water = data[CELLS + at];
    // A narrow river keeps some colour in a wide sample.
    if (water & 63) mix(out, WATER[water >> 6], ((water & 63) / 63) ** .6);
    for (let c = 0; c < 3; c++) pixels[at * 4 + c] = out[c] * open[at * 4 + 3];
    pixels[at * 4 + 3] = 255;
  }
}

// `TEXELS` texels per tile: round shores, rocks and clearings, single crowns
// and stumps.
function paintTiles({ x, y, data }, open, { felled, planted, sown }, { classes, floor, field }, pixels) {
  const wide = STRIDE * TEXELS, out = [0, 0, 0];
  const rocks = new Float32Array(CELLS), solid = new Float32Array(CELLS), wood = new Float32Array(CELLS), crops = new Float32Array(CELLS), wet = new Float32Array(CELLS);
  for (let at = 0; at < CELLS; at++) {
    rocks[at] = rockAt(data, at);
    solid[at] = rocks[at] > .5 ? rocks[at] : 0;
    wood[at] = data[at] !== 255 && (data[at] || planted[at]) ? 1 : 0;
    crops[at] = sown[at] ? 1 : 0;
    wet[at] = (data[CELLS + at] & 63) / 63;
  }
  const height = new Float32Array(wide * wide), heights = rockHeights(data, 2);
  for (let ty = 0; ty < wide; ty++) for (let tx = 0; tx < wide; tx++) {
    const at = Math.floor(ty / TEXELS) * STRIDE + Math.floor(tx / TEXELS);
    if (data[at] === 255) continue;
    // The four samples around this texel and their shares.
    const u = Math.max(0, Math.min(STRIDE - 1, (tx + .5) / TEXELS - .5)), v = Math.max(0, Math.min(STRIDE - 1, (ty + .5) / TEXELS - .5));
    const x0 = Math.floor(u), y0 = Math.floor(v), fx = u - x0, fy = v - y0;
    const a = y0 * STRIDE + x0, b = a + (x0 + 1 < STRIDE ? 1 : 0), down = y0 + 1 < STRIDE ? STRIDE : 0;
    const wa = (1 - fx) * (1 - fy), wb = fx * (1 - fy), wc = (1 - fx) * fy, wd = fx * fy;
    const between = values => values[a] * wa + values[b] * wb + values[a + down] * wc + values[b + down] * wd;
    const landBetween = c => open[a * 4 + c] * wa + open[b * 4 + c] * wb + open[(a + down) * 4 + c] * wc + open[(b + down) * 4 + c] * wd;
    for (let c = 0; c < 3; c++) out[c] = landBetween(c);
    const crop = between(crops);
    if (crop) mix(out, field, within((crop - .2) * 1.7));
    const rock = between(solid);
    if (rock) mix(out, rockFace(heights, at, out, classes), within((rock - .35) * 3.3) * .85);
    const litter = between(wood);
    if (litter) mix(out, floor, within((litter - .2) * 1.7) * .85);
    const water = between(wet);
    if (water > .28) {
      const kinds = [at, at + 1, at - 1, at + STRIDE, at - STRIDE].find(i => data[CELLS + i] & 63);
      mix(out, palette[4], within((water - .28) * 6) * .7);
      mix(out, WATER[(data[CELLS + (kinds ?? at)] ?? 0) >> 6], within((water - .42) * 8));
      height[ty * wide + tx] = water > .5 ? 9 : 0;
    }
    const light = landBetween(3) * (.97 + .06 * noise(tx + x * 512, ty + y * 512)), p = (ty * wide + tx) * 4;
    for (let c = 0; c < 3; c++) pixels[p + c] = out[c] * light;
    pixels[p + 3] = 255;
  }
  for (let at = 0; at < CELLS; at++) {
    const rock = rocks[at], tree = data[at] || planted[at], boulder = !tree && rock > 0 && rock <= .5;
    if (!boulder && !tree || data[at] === 255) continue;
    const sx = at % STRIDE, sy = Math.floor(at / STRIDE);
    const chance = noise(sx + x * SIDE, sy + y * SIDE), other = noise(sy + y * SIDE, sx + x * SIDE + 7);
    const cx = (sx + .5 + (chance - .5) * .4) * TEXELS, cy = (sy + .5 + (other - .5) * .4) * TEXELS;
    const gone = felled[at] > 0;
    if (gone && noise(sx + x * SIDE + 13, sy + y * SIDE) > STUMPS) continue;
    const radius = boulder ? (.32 + chance * .12) * TEXELS : gone ? .8 : (.55 + chance * .22) * TEXELS;
    const tone = .86 + other * .3;
    for (let ty = Math.max(0, Math.floor(cy - radius)); ty < Math.min(wide, cy + radius); ty++) {
      for (let tx = Math.max(0, Math.floor(cx - radius)); tx < Math.min(wide, cx + radius); tx++) {
        const dx = (tx + .5 - cx) / radius, dy = (ty + .5 - cy) / radius, rise = 1 - dx * dx - dy * dy;
        const t = ty * wide + tx;
        if (rise <= 0 || rise + chance * .2 <= height[t] || !pixels[t * 4 + 3]) continue;
        height[t] = rise + chance * .2;
        const light = gone ? 1 : tone * (.78 + rise * .34 - (dx + dy) * .22);
        const colour = boulder ? classes[ROCK] : gone ? STUMP : palette[FOREST];
        for (let c = 0; c < 3; c++) pixels[t * 4 + c] = colour[c] * light;
      }
    }
  }
}

// `counts` holds per sample the tiles felled, those where the match placed a
// tree, and those a farm has sown.
export function squarePixels(square, land, counts) {
  const wide = STRIDE * (square.tiles ? TEXELS : 1);
  const pixels = new Uint8ClampedArray(wide * wide * 4);
  (square.tiles ? paintTiles : paintSamples)(square, landOf(square, land), counts, land.colours, pixels);
  walls(square, pixels, land.colours.classes[ROCK]);
  return pixels;
}

export function paintSquare(square, land, counts) {
  return putSquare(square, squarePixels(square, land, counts));
}

export function putSquare(square, pixels) {
  const wide = STRIDE * (square.tiles ? TEXELS : 1);
  const canvas = square.canvas ?? document.createElement('canvas');
  if (canvas.width !== wide) canvas.width = canvas.height = wide;
  canvas.getContext('2d').putImageData(new ImageData(pixels, wide, wide), 0, 0);
  return canvas;
}
