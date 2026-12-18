import { actorColour } from '/minimap.js';
import { countText, dotSteps } from '/navigation/landscape/fights.js';

// Command buttons retain the General portrait. Map hosts use the unit portraits.
export function drawPortraitToken(context, x, y, size, type, colour, art) {
  const w = size * .5, h = size * .44;
  const rim = new Path2D();
  rim.moveTo(x - w, y - h); rim.lineTo(x + w, y - h);
  rim.lineTo(x + w, y + h * .4);
  rim.quadraticCurveTo(x + w, y + h * .75, x, y + h * 1.2);
  rim.quadraticCurveTo(x - w, y + h * .75, x - w, y + h * .4);
  rim.closePath();
  context.fillStyle = art ? colour : '#211b16'; context.strokeStyle = '#17130f';
  context.lineWidth = size * .16; context.stroke(rim); context.fill(rim);
  if (art) {
    const draw = Math.min(w * 1.72 / art.width, h * 1.8 / art.height);
    const wide = art.width * draw, high = art.height * draw;
    context.save(); context.clip(rim);
    context.imageSmoothingQuality = 'high';
    context.drawImage(art, x - wide / 2, y - high / 2, wide, high);
    context.restore();
  }
  context.lineWidth = size * .07; context.strokeStyle = colour; context.stroke(rim);
}

// A bubble grows with the square root of its headcount, so its area follows
// strength: 1 man is a 26 px token, 100 men 46, 800 men 86, 3600 men and more 150.
export const HALO_MEN = 1500;
export const NAMED = 5;
// Past 3300 men (150 px) it keeps growing, slowly, one octave of men for 40 px,
// so the biggest hosts are still told apart instead of all wearing one size.
export const MIN_BUBBLE = 24, KNEE_BUBBLE = 150;
const KNEE_MEN = ((KNEE_BUBBLE - MIN_BUBBLE) / 2.2) ** 2;
export const armyDiameter = count => {
  const size = MIN_BUBBLE + 2.2 * Math.sqrt(count);
  return size <= KNEE_BUBBLE ? size : KNEE_BUBBLE + 40 * Math.log2(count / KNEE_MEN);
};
const WORKER = 20;

// The most represented unit kinds of a group, biggest first. Kinds below 15% of
// the men are noise; the first always stays.
export function topKinds(group, most) {
  const list = group.kinds ? [...group.kinds] : [[group.kind, group.count]];
  list.sort((a, b) => b[1] - a[1] || a[0] - b[0]);
  const shown = [];
  for (const entry of list) {
    if (shown.length === most || (shown.length && entry[1] < group.count * .15)) break;
    shown.push(entry);
  }
  return shown;
}

// Portrait tiles inside a disc of radius R (CSS px, origin at the centre).
function layout(count, R) {
  if (count === 1) return [[0, 0, R * 1.5]];
  if (count === 2) return [[-R * .5, 0, R * 1.0], [R * .5, 0, R * 1.0]];
  return [[0, -R * .42, R * .98], [-R * .52, R * .42, R * .86], [R * .52, R * .42, R * .86]];
}

function tile(context, art, x, y, s, colour, text) {
  context.save();
  context.beginPath(); context.roundRect(x - s / 2, y - s / 2, s, s, s * .2);
  context.fillStyle = colour; context.globalAlpha = .55; context.fill(); context.globalAlpha = 1;
  context.clip();
  if (art) {
    const draw = Math.max(s / art.width, s / art.height);
    context.imageSmoothingQuality = 'high';
    context.drawImage(art, x - art.width * draw / 2, y - art.height * draw / 2, art.width * draw, art.height * draw);
  }
  context.restore();
  context.beginPath(); context.roundRect(x - s / 2, y - s / 2, s, s, s * .2);
  context.lineWidth = 1; context.strokeStyle = 'rgba(23,19,15,.8)'; context.stroke();
  if (text) {
    const font = Math.max(9, s * .3);
    context.font = `bold ${font}px Georgia,serif`; context.textAlign = 'center'; context.textBaseline = 'middle';
    context.lineWidth = 3; context.lineJoin = 'round'; context.strokeStyle = '#140f08';
    context.strokeText(text, x, y + s / 2 - font * .45); context.fillStyle = '#fff6d8'; context.fillText(text, x, y + s / 2 - font * .45);
  }
}

// The army bubble: a player-colour ring around the portraits of its most
// represented unit kinds, with their counts once it is big enough to hold them.
function bubble(context, x, y, size, group, colour, artFor, threat, u) {
  const R = size / 2, ring = Math.min(7, Math.max(2.5, size * .07));
  context.save(); context.translate(x, y); context.scale(u, u);
  if (threat || (group.friendly && group.count >= HALO_MEN)) {
    const glow = context.createRadialGradient(0, 0, R * .8, 0, 0, R + 9);
    glow.addColorStop(0, threat ? 'rgba(255,50,30,.75)' : colour); glow.addColorStop(1, 'transparent');
    context.globalAlpha = threat ? 1 : .5; context.fillStyle = glow;
    context.beginPath(); context.arc(0, 0, R + 9, 0, Math.PI * 2); context.fill(); context.globalAlpha = 1;
  }
  context.beginPath(); context.arc(0, 0, R, 0, Math.PI * 2);
  context.fillStyle = '#1d1812'; context.fill();
  context.save(); context.clip();
  const kinds = topKinds(group, size >= 56 ? 3 : size >= 40 ? 2 : 1);
  const spots = layout(kinds.length, R - ring * .6);
  kinds.forEach(([kind, n], i) => {
    const [dx, dy, s] = spots[i];
    tile(context, kind >= 0 ? artFor(kind) : null, dx, dy, s, colour, size >= 64 && kinds.length > 1 ? countText(n) : '');
  });
  context.restore();
  context.lineWidth = ring + 2; context.strokeStyle = '#17130f';
  context.beginPath(); context.arc(0, 0, R - ring / 2 + 1, 0, Math.PI * 2); context.stroke();
  context.lineWidth = ring; context.strokeStyle = colour;
  context.beginPath(); context.arc(0, 0, R - ring / 2, 0, Math.PI * 2); context.stroke();
  if (threat) {
    context.lineWidth = 2.5; context.strokeStyle = '#ff3b2a'; context.setLineDash([5, 3]);
    context.beginPath(); context.arc(0, 0, R + 4, 0, Math.PI * 2); context.stroke(); context.setLineDash([]);
  }
  context.restore();
}

// Villagers and traders: a small dashed medallion, never an army.
function worker(context, x, y, group, colour, artFor, u) {
  const R = WORKER / 2;
  context.save(); context.translate(x, y); context.scale(u, u);
  context.beginPath(); context.arc(0, 0, R, 0, Math.PI * 2); context.fillStyle = '#524126'; context.fill();
  context.save(); context.clip();
  const art = group.kind >= 0 ? artFor(group.kind) : null;
  if (art) context.drawImage(art, -R, -R, WORKER, WORKER);
  context.restore();
  context.lineWidth = 2; context.strokeStyle = colour; context.setLineDash([4, 2]); context.stroke(); context.setLineDash([]);
  context.restore();
}

// Count plate under a symbol: dark parchment ink.
function drawPlate(context, x, y, text, font, rim, mine, u) {
  context.font = `bold ${font * u}px Georgia,serif`;
  context.textAlign = 'center'; context.textBaseline = 'middle';
  const w = context.measureText(text).width + 8 * u, h = (font + 5) * u;
  context.beginPath(); context.roundRect(x - w / 2, y - h / 2, w, h, 3 * u);
  context.fillStyle = 'rgba(22,16,9,.92)'; context.fill();
  context.lineWidth = u; context.strokeStyle = rim; context.stroke();
  context.fillStyle = mine ? '#fff6d8' : '#ddd'; context.fillText(text, x, y + .5 * u);
}

// Parchment name above one of the biggest armies.
function drawName(context, x, y, text, colour, u) {
  context.font = `italic bold ${13 * u}px Georgia,serif`;
  context.textAlign = 'center'; context.textBaseline = 'middle';
  const w = context.measureText(text).width + 12 * u, h = 18 * u;
  context.fillStyle = 'rgba(250,244,228,.92)'; context.fillRect(x - w / 2, y - h / 2, w, h);
  context.lineWidth = 1.5 * u; context.strokeStyle = colour; context.strokeRect(x - w / 2, y - h / 2, w, h);
  context.fillStyle = '#1d140a'; context.fillText(text, x, y + .5 * u);
}

// Search offsets, in CSS pixels, for the nearest free rectangle around a centroid.
const STEP = 44;
const centre = [[0, 0]], steps = [...centre];
for (const ring of [1, 2]) for (const dy of [0, -1, 1, -2, 2]) for (const dx of [0, -1, 1, -2, 2]) {
  if (Math.max(Math.abs(dx), Math.abs(dy)) === ring) steps.push([dx * STEP, dy * STEP]);
}

// Small tokens may spread farther than a fight badge does, to clear a big host.
const spread = [...dotSteps];
for (const r of [80, 96, 112]) spread.push([-r, 0], [r, 0], [0, -r], [0, r], [-r, -r], [r, -r], [-r, r], [r, r]);

const inside = (group, homes) => homes.some(({ x, y, r }) =>
  (group.world[0] - x) ** 2 + (group.world[1] - y) ** 2 < r * r);

// One symbol per army at its centroid, biggest first so they win the space.
// Small groups are tokens of the same kind, never dots; a symbol that finds no
// free cell is drawn over its neighbours instead of being dropped. Hostile
// groups inside one of your `homes` (world circles) take a red warning ring.
export function drawUnits(context, groups, project, width, height, scale, space, artFor, realms = new Map(), homes = []) {
  const picks = [], named = [];
  let representedUnits = 0;
  const u = 1 / scale;
  for (const group of groups) {
    const [x, y] = project(group.world);
    if (!(x >= 0 && y >= 0 && x < width && y < height)) continue;
    representedUnits += group.count;
    const px = x * scale, py = y * scale, mine = group.friendly, colour = actorColour(group.colour);
    const eco = !!(group.type & 2);
    const threat = !mine && !eco && homes.length > 0 && inside(group, homes);
    const size = eco ? WORKER : armyDiameter(group.count) + (threat ? 6 : 0);
    const fs = Math.min(16, Math.max(10, size * .22));
    const text = group.count > 1 ? countText(group.count) : '';
    const label = !eco && named.length < NAMED && group.count >= (mine ? 30 : 200)
      ? `${mine ? 'Your host' : realms.get(group.owner) ?? 'Hostile host'} · ${countText(group.count)}` : '';
    context.font = `italic bold ${13 * u}px Georgia,serif`;
    const halfName = label ? context.measureText(label).width * scale / 2 + 8 : 0;
    const bottom = size * .5 + (text ? fs * 1.5 + 4 : 3);
    const rect = ([dx, dy], name) => {
      const half = Math.max(size / 2 + 3, text ? 14 : 0, name ? halfName : 0);
      return [px + dx - half, py + dy - size * .5 - (name ? 26 : 3), px + dx + half, py + dy + bottom];
    };
    // Spread small tokens tightly; avoid scattering stacks of opponents around occupied towns.
    const options = size < 40 ? spread : mine || groups.length <= 12 || space.owner(...rect(centre[0], false)) === -1 ? steps : centre;
    const place = name => options.find(step => {
      const box = rect(step, name);
      return box[0] >= 0 && box[1] >= 0 && box[2] <= width * scale
        && box[3] <= height * scale && space.free(...box);
    });
    const namedSpot = label && place(true);
    const found = namedSpot || place(false), step = found || centre[0];
    // A symbol with no free cell overlaps its neighbours, but never the HUD.
    if (!found && space.at(px, py) === -1) continue;
    if (found) space.take(...rect(step, namedSpot), -2);
    const sx = x + step[0] * u, sy = y + step[1] * u;
    if (eco) worker(context, sx, sy, group, colour, artFor, u);
    else bubble(context, sx, sy, size, group, colour, artFor, threat, u);
    if (text) drawPlate(context, sx, sy + (size * .5 + fs * .7) * u, text, fs, colour, mine, u);
    if (namedSpot) named.push({ text: label, sx, sy, size, colour });
    picks.push({ x: sx, y: sy, radius: size * .5 * u, count: group.count, kind: group.kind, class: group.type,
      art: group.kind >= 0 && !!artFor(group.kind), hostile: !mine, threat, world: group.world });
  }
  let labels = 0;
  for (const { text, sx, sy, size, colour } of named) {
    const ly = sy / u - size * .5 - 14;
    drawName(context, sx, ly * u, text, colour, u);
    labels++;
  }
  return { picks, representedUnits, labels };
}
