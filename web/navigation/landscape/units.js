import { actorColour } from '/minimap.js';
import { countText, swords } from '/navigation/landscape/fights.js';
import { grow } from '/navigation/landscape/layout/declutter.js';
import { drawChip, drawMedallion, medallionReady, medallionSize } from '/navigation/landscape/heroes/medallion.js';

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
export const MIN_BUBBLE = 24, KNEE_BUBBLE = 46;
const KNEE_MEN = ((KNEE_BUBBLE - MIN_BUBBLE) / 2.2) ** 2;
export const armyDiameter = count => {
  const size = MIN_BUBBLE + 2.2 * Math.sqrt(count);
  return size <= KNEE_BUBBLE ? size : KNEE_BUBBLE + 14 * Math.log2(count / KNEE_MEN);
};
// The medallion size of an army that has a General, or 0 for one that has none
// (or while the medallion art is still decoding).
export const heroSize = group => {
  const size = group.generals > 0 && !(group.type & 2) ? medallionSize(group.count, group.friendly) : 0;
  return size && medallionReady('general', group.friendly, size) ? size : 0;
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

// The glow of a threatened host, or of one of your armies of 1,500+ men. The
// context is centred on the symbol and scaled to CSS px.
function halo(context, size, group, colour, threat) {
  if (!threat && !(group.friendly && group.count >= HALO_MEN)) return;
  const R = size / 2;
  const glow = context.createRadialGradient(0, 0, R * .8, 0, 0, R + 9);
  glow.addColorStop(0, threat ? 'rgba(255,50,30,.75)' : colour); glow.addColorStop(1, 'transparent');
  context.globalAlpha = threat ? 1 : .5; context.fillStyle = glow;
  context.beginPath(); context.arc(0, 0, R + 9, 0, Math.PI * 2); context.fill(); context.globalAlpha = 1;
}

// An army with a General is his role medallion, sized by the army's tier.
function hero(context, x, y, size, group, colour, threat, u) {
  context.save(); context.translate(x, y); context.scale(u, u);
  halo(context, size, group, colour, threat);
  context.restore();
  drawMedallion(context, x, y, size, 'general', group.friendly, colour, u);
}

// The army bubble: a player-colour ring around the portraits of its most
// represented unit kinds, with their counts once it is big enough to hold them.
function bubble(context, x, y, size, group, colour, artFor, threat, u) {
  const R = size / 2, ring = Math.min(7, Math.max(2.5, size * .07));
  context.save(); context.translate(x, y); context.scale(u, u);
  halo(context, size, group, colour, threat);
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
  ownerRing(context, group, colour, R - ring / 2);
  if (group.owners && group.fighting > 0) swords(context, R * .72, -R * .72, Math.max(16, R * .6));
  if (threat) {
    context.lineWidth = 2.5; context.strokeStyle = '#ff3b2a'; context.setLineDash([5, 3]);
    context.beginPath(); context.arc(0, 0, R + 4, 0, Math.PI * 2); context.stroke(); context.setLineDash([]);
  }
  context.restore();
}

function ownerRing(context, group, colour, radius) {
  if (group.owners) {
    // A mixed bubble: the ring is split among its owners by headcount.
    let from = -Math.PI / 2;
    for (const share of group.owners) {
      const to = from + share.count / group.count * Math.PI * 2;
      context.strokeStyle = actorColour(share.colour);
      context.beginPath(); context.arc(0, 0, radius, from, to); context.stroke();
      from = to;
    }
  } else {
    context.strokeStyle = colour;
    context.beginPath(); context.arc(0, 0, radius, 0, Math.PI * 2); context.stroke();
  }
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
  context.lineWidth = 2; context.setLineDash([4, 2]);
  ownerRing(context, group, colour, R);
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

// A hostile host only needs the home circles covering its world cell.
function homeIndex(homes) {
  const cells = new Map(), cell = x => Math.floor(x / 64);
  for (const home of homes) {
    const { x, y, r } = home;
    for (let i = cell(x - r); i <= cell(x + r); i++) {
      for (let j = cell(y - r); j <= cell(y + r); j++) {
        const key = i * 65536 + j;
        if (!cells.has(key)) cells.set(key, []);
        cells.get(key).push(home);
      }
    }
  }
  return ([x, y]) => cells.get(cell(x) * 65536 + cell(y))?.some(home =>
    (x - home.x) ** 2 + (y - home.y) ** 2 < home.r ** 2) ?? false;
}

// Reserve the complete painted envelope before placing cards and optional names.
export function planUnits(context, groups, project, width, height, scale, space, homes, prepareCards) {
  const entries = [], inside = homeIndex(homes);
  for (const group of groups) {
    const [x, y] = project(group.world);
    if (!(x >= 0 && y >= 0 && x < width && y < height)) continue;
    const ax = x * scale, ay = y * scale, eco = !!(group.type & 2);
    if (space.at(ax, ay) === -1) continue;
    const medal = heroSize(group);
    const size = medal || (eco ? workerDiameter(group.count) : armyDiameter(group.count));
    const threat = !group.friendly && !eco && inside(group.world);
    const margin = threat || (!eco && group.count >= HALO_MEN) ? 10 : group.fighting ? 6 : 3;
    const r = size / 2 + margin;
    const fs = Math.min(16, Math.max(10, size * .22));
    const text = group.count > 1 ? countText(group.count) : '';
    context.font = `bold ${fs / scale}px Georgia,serif`;
    const half = text ? Math.max(r, context.measureText(text).width * scale / 2 + 6) : r;
    const below = text ? r + fs + 7 : r;
    entries.push({ group, ax, ay, r, half, below, size, eco, medal, threat, fs, text });
  }
  const cards = prepareCards?.(entries);
  // A General and its host travel as a single piece. Reserve the shield on
  // the right rim, but report the actual button separately through the DOM.
  const placed = [];
  for (const entry of entries) {
    const { ax, ay, half, r, below, eco, card } = entry;
    const extra = card ? 45 : 0;
    const point = space.place(ax + extra, ay, half + extra, card ? Math.max(r, 22) : r,
      card ? Math.max(below, 22) : below, -2, card ? 'card' : eco ? 'worker' : 'army');
    if (!point) continue;
    const px = point[0] - extra, py = point[1];
    entry.px = px; entry.py = py;
    if (card) {
      space.boxes.push({ kind: 'army', x0: px - half, y0: py - r, x1: px + half, y1: py + below });
      cards.attach(entry);
    }
    placed.push(entry);
  }
  cards?.generals();
  return { entries: placed, cards };
}

export function drawUnits(context, groups, project, width, height, scale, space, artFor, realms = new Map(), homes = [],
  entries = planUnits(context, groups, project, width, height, scale, space, homes).entries) {
  const picks = [];
  let representedUnits = 0, labels = 0;
  const u = 1 / scale;
  // Paint tethers underneath the hosts and labels, never across their faces.
  context.beginPath();
  for (const { ax, ay, px, py, r } of entries) {
    if (Math.hypot(ax - px, ay - py) <= r + 12) continue;
    context.moveTo(ax * u, ay * u); context.lineTo(px * u, py * u);
  }
  context.strokeStyle = '#fff1be80'; context.lineWidth = u; context.stroke();
  for (const { group, px, py, r, size, eco, medal, threat, fs, text } of entries) {
    representedUnits += group.count;
    const x = px * u, y = py * u, mine = group.friendly, colour = actorColour(group.colour);
    if (eco) worker(context, x, y, size, group, colour, artFor, u);
    else if (medal) hero(context, x, y, size, group, colour, threat, u);
    else bubble(context, x, y, size, group, colour, artFor, threat, u);
    if (medal && mine) drawChip(context, x, y - (size / 2 + 11) * u, 'General', colour, u);
    if (text) drawPlate(context, x, y + (r + (fs + 5) / 2) * u, text, fs, colour, mine, u);
    if (!eco && !medal && group.count >= (mine ? 30 : 200)) {
      const label = `${mine ? 'Your host' : realms.get(group.owner) ?? 'Hostile host'} · ${countText(group.count)}`;
      context.font = `italic bold ${13 * u}px Georgia,serif`;
      const half = context.measureText(label).width * scale / 2 + 8;
      for (const ly of [py - r - 20, py + r + fs + 27]) {
        const box = [px - half, ly - 11, px + half, ly + 11];
        if (box[0] < 0 || box[1] < 0 || box[2] > width * scale || box[3] > height * scale || !space.free(...box)) continue;
        space.take(...box, -4, 'name');
        drawName(context, x, ly * u, label, colour, u);
        labels++;
        break;
      }
    }
    picks.push({ x, y, radius: size * .5 * u, lane: 0, count: group.count,
      kind: group.kind, class: group.type, art: group.kind >= 0 && !!artFor(group.kind), hostile: !mine, threat,
      world: group.world, r: size / 2, medal: medal ? size : 0, pewter: !!medal && !mine });
  }
  return { picks, representedUnits, labels };
}
