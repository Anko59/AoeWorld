import { actorColour } from '/minimap.js';
import { countText, swords } from '/navigation/landscape/fights.js';
import { grow } from '/navigation/landscape/layout/declutter.js';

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

// A bubble grows with the square root of its headcount up to 100 men (46 px),
// then one octave of men adds 14 px: 1 man is a 26 px token, 100 men 46, 800 men
// 88, 40000 men 166. Past the knee it must grow slowly: symbols merge where they
// overlap, and a bubble whose area followed its men would swallow a whole
// continent of armies into one.
export const HALO_MEN = 1500;
export const NAMED = 5;
export const MIN_BUBBLE = 24, KNEE_BUBBLE = 46;
const KNEE_MEN = ((KNEE_BUBBLE - MIN_BUBBLE) / 2.2) ** 2;
export const armyDiameter = count => {
  const size = MIN_BUBBLE + 2.2 * Math.sqrt(count);
  return size <= KNEE_BUBBLE ? size : KNEE_BUBBLE + 14 * Math.log2(count / KNEE_MEN);
};
const WORKER = 20;
export const workerDiameter = count => grow(WORKER, count);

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
  context.lineWidth = ring;
  if (group.owners) {
    // A mixed bubble: the ring is split among its owners by headcount.
    let from = -Math.PI / 2;
    for (const share of group.owners) {
      const to = from + share.count / group.count * Math.PI * 2;
      context.strokeStyle = actorColour(share.colour);
      context.beginPath(); context.arc(0, 0, R - ring / 2, from, to); context.stroke();
      from = to;
    }
    if (group.fighting > 0) swords(context, R * .72, -R * .72, Math.max(16, R * .6));
  } else {
    context.strokeStyle = colour;
    context.beginPath(); context.arc(0, 0, R - ring / 2, 0, Math.PI * 2); context.stroke();
  }
  if (threat) {
    context.lineWidth = 2.5; context.strokeStyle = '#ff3b2a'; context.setLineDash([5, 3]);
    context.beginPath(); context.arc(0, 0, R + 4, 0, Math.PI * 2); context.stroke(); context.setLineDash([]);
  }
  context.restore();
}

// Villagers and traders: a small dashed medallion, never an army.
function worker(context, x, y, size, group, colour, artFor, u) {
  const R = size / 2;
  context.save(); context.translate(x, y); context.scale(u, u);
  context.beginPath(); context.arc(0, 0, R, 0, Math.PI * 2); context.fillStyle = '#524126'; context.fill();
  context.save(); context.clip();
  const art = group.kind >= 0 ? artFor(group.kind) : null;
  if (art) {
    // Cover the disc: scale to the longer side and crop, never stretch.
    const draw = Math.max(size / art.width, size / art.height);
    context.imageSmoothingQuality = 'high';
    context.drawImage(art, -art.width * draw / 2, -art.height * draw / 2, art.width * draw, art.height * draw);
  }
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

const inside = (group, homes) => homes.some(({ x, y, r }) =>
  (group.world[0] - x) ** 2 + (group.world[1] - y) ** 2 < r * r);

// Placed unit discs, binned in 64 px cells (every disc is under 128 px wide).
function discs() {
  const cells = new Map();
  const at = (x, y) => Math.floor(x / 64) * 65536 + Math.floor(y / 64);
  return {
    add(disc) {
      const key = at(disc.x, disc.y);
      (cells.get(key) ?? cells.set(key, []).get(key)).push(disc);
    },
    hit(x, y, r, self, lane) {
      for (let dx = -2; dx <= 2; dx++) for (let dy = -2; dy <= 2; dy++) {
        for (const d of cells.get(at(x + dx * 64, y + dy * 64)) ?? []) {
          if ((self === undefined || d.self !== self) && (lane === undefined || d.lane === lane) && (d.x - x) ** 2 + (d.y - y) ** 2 < (d.r + r) ** 2) return true;
        }
      }
      return false;
    },
  };
}

// Offsets, in CSS pixels, to try when a symbol of another owner sits on a spot.
const offsets = [];
for (const r of [18, 36, 54, 72, 96, 112]) {
  for (const [dx, dy] of [[-1, 0], [1, 0], [0, -1], [0, 1], [-1, -1], [1, -1], [-1, 1], [1, 1]]) offsets.push([dx * r, dy * r]);
}

// One symbol per merged group, biggest first. groups.js merged every pair of
// same-lane symbols that overlap, so only symbols of different owners can meet:
// those slide to the nearest free spot, never onto a placed symbol. Units are the
// top layer: they draw over buildings and resources and never move for them.
// Hostile groups inside one of your `homes` (world circles) take a red warning ring.
export function drawUnits(context, groups, project, width, height, scale, space, artFor, realms = new Map(), homes = []) {
  const picks = [], named = [], placed = discs(), claims = discs(), waiting = [];
  let representedUnits = 0;
  const u = 1 / scale;
  const entries = [];
  for (const group of groups) {
    const [x, y] = project(group.world);
    if (!(x >= 0 && y >= 0 && x < width && y < height)) continue;
    const px = x * scale, py = y * scale, eco = !!(group.type & 2);
    const size = eco ? workerDiameter(group.count) : armyDiameter(group.count);
    const below = size * .5 + (group.count > 1 ? Math.min(16, Math.max(10, size * .22)) * 1.5 + 4 : 3);
    const entry = { group, px, py, size, eco, r: size / 2, below, lane: 0 };
    entries.push(entry);
    if (placed.hit(px, py, entry.r) || space.hud(px - entry.r, py - entry.r, px + entry.r, py + entry.below)) { waiting.push(entry); claims.add({ x: px, y: py, r: entry.r, self: entry, lane: entry.lane }); }
    else placed.add({ x: px, y: py, r: entry.r });
  }
  for (const entry of waiting) {
    const { px, py, r } = entry;
    const reach = entry.size < 40 ? 112 : 88;
    const free = offsets.find(([dx, dy]) => {
      if (Math.max(Math.abs(dx), Math.abs(dy)) > reach) return false;
      const x = px + dx, y = py + dy;
      return x - r >= 0 && y - r >= 0 && x + r <= width * scale && y + r <= height * scale
        && !space.hud(x - r, y - r, x + r, y + entry.below) && !placed.hit(x, y, r) && !claims.hit(x, y, r, entry, entry.lane);
    });
    // A symbol that finds no free spot overlaps its neighbours, but never the HUD.
    if (!free && space.at(px, py) === -1) entry.hidden = true;
    entry.px = px + (free ? free[0] : 0); entry.py = py + (free ? free[1] : 0);
    placed.add({ x: entry.px, y: entry.py, r });
  }
  for (const { group, px, py, size, eco, hidden } of entries) {
    if (hidden) continue;
    representedUnits += group.count;
    const x = px * u, y = py * u, mine = group.friendly, colour = actorColour(group.colour);
    const threat = !mine && !eco && homes.length > 0 && inside(group, homes);
    const fs = Math.min(16, Math.max(10, size * .22));
    const text = group.count > 1 ? countText(group.count) : '';
    if (eco) worker(context, x, y, size, group, colour, artFor, u);
    else bubble(context, x, y, size, group, colour, artFor, threat, u);
    if (text) drawPlate(context, x, y + (size * .5 + fs * .7) * u, text, fs, colour, mine, u);
    if (!eco && named.length < NAMED && group.count >= (mine ? 30 : 200)) {
      const label = `${mine ? 'Your host' : realms.get(group.owner) ?? 'Hostile host'} · ${countText(group.count)}`;
      context.font = `italic bold ${13 * u}px Georgia,serif`;
      const half = context.measureText(label).width * scale / 2 + 8;
      // Name plates climb above their symbol until they clear every other plate.
      for (let lift = 0; lift <= 80; lift += 22) {
        const box = [px - half, py - size * .5 - 26 - lift, px + half, py - size * .5 - 3 - lift];
        if (space.hud(...box) || named.some(n => box[0] < n.box[2] && n.box[0] < box[2] && box[1] < n.box[3] && n.box[1] < box[3])) continue;
        named.push({ text: label, sx: x, sy: y, size, colour, lift, box });
        break;
      }
    }
    space.take(px - size / 2, py - size / 2, px + size / 2, py + size * .5 + (text ? fs * 1.5 + 4 : 3), -2);
    picks.push({ x, y, radius: size * .5 * u, lane: 0, count: group.count,
      kind: group.kind, class: group.type, art: group.kind >= 0 && !!artFor(group.kind), hostile: !mine, threat,
      world: group.world, r: size / 2 });
  }
  let labels = 0;
  for (const { text, sx, sy, size, colour, lift } of named) {
    const ly = sy / u - size * .5 - 14 - lift;
    drawName(context, sx, ly * u, text, colour, u);
    labels++;
  }
  return { picks, representedUnits, labels };
}
