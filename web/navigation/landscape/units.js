import { actorColour } from '/minimap.js';
import { countText, swords } from '/navigation/landscape/fights.js';
import { grow } from '/navigation/landscape/layout/declutter.js';
import { FOE, OWN, SEEN } from '/navigation/landscape/layout/group.js';
import { leadShare } from '/navigation/landscape/groups.js';
import { CLEAR } from '/navigation/landscape/space.js';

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
    // Cover the shield, from its top to its point: crop, never leave a gap.
    const draw = Math.max(w * 2 / art.width, h * 2.2 / art.height);
    const wide = art.width * draw, high = art.height * draw;
    context.save(); context.clip(rim);
    context.imageSmoothingQuality = 'high';
    context.drawImage(art, x - wide / 2, y + h * .1 - high / 2, wide, high);
    context.restore();
  }
  context.lineWidth = size * .07; context.strokeStyle = colour; context.stroke(rim);
}

// A bubble grows with the square root of its headcount up to 100 men (46 px),
// then one octave of men adds 14 px: 1 man is a 26 px token, 100 men 46, 800 men
// 88, 40000 men 166.
export const HALO_MEN = 1500;
export const MIN_BUBBLE = 24, KNEE_BUBBLE = 46;
const KNEE_MEN = ((KNEE_BUBBLE - MIN_BUBBLE) / 2.2) ** 2;
export const armyDiameter = count => {
  const size = MIN_BUBBLE + 2.2 * Math.sqrt(count);
  return size <= KNEE_BUBBLE ? size : KNEE_BUBBLE + 14 * Math.log2(count / KNEE_MEN);
};
const WORKER = 20;
export const workerDiameter = count => grow(WORKER, count);

const plateSize = size => Math.min(16, Math.max(10, size * .22));
// The room a bubble and its count plate need, glow included.
function box(size, count, margin) {
  const r = size / 2 + margin, font = plateSize(size), text = countText(count);
  return { half: Math.max(r, text.length * font * .32 + 7), above: r, below: count > 1 ? r + font + 7 : r };
}
export const armyBox = group => box(armyDiameter(group.count), group.count, group.side === FOE || group.count >= HALO_MEN ? 9 : 3);
export const workerBox = group => box(workerDiameter(group.count), group.count, 3);

// Portraits leave the owner's colour transparent: `tint` fills those parts.
function face(context, x, y, R, art, ground, tint = null) {
  context.save();
  context.beginPath(); context.arc(x, y, R, 0, Math.PI * 2);
  context.fillStyle = ground; context.fill(); context.clip();
  if (art) {
    if (tint) { const held = context.globalAlpha; context.globalAlpha = held * .55; context.fillStyle = tint; context.fill(); context.globalAlpha = held; }
    // Cover the disc: scale to the longer side and crop, never stretch.
    const draw = Math.max(2 * R / art.width, 2 * R / art.height);
    context.imageSmoothingQuality = 'high';
    context.drawImage(art, x - art.width * draw / 2, y - art.height * draw / 2, art.width * draw, art.height * draw);
  }
  context.restore();
}

// The rim in the owner's colour, split by headcount when several share it.
function rim(context, group, x, y, radius) {
  const shares = [...group.shares].sort((a, b) => b.count - a.count || a.owner - b.owner);
  let from = -Math.PI / 2;
  for (const share of shares) {
    const to = from + share.count / group.count * Math.PI * 2;
    context.strokeStyle = actorColour(share.colour);
    context.beginPath(); context.arc(x, y, radius, from, to); context.stroke();
    from = to;
  }
}

function glow(context, x, y, R, colour, alpha) {
  const light = context.createRadialGradient(x, y, R * .8, x, y, R + 9);
  light.addColorStop(0, colour); light.addColorStop(1, 'transparent');
  context.globalAlpha = alpha; context.fillStyle = light;
  context.beginPath(); context.arc(x, y, R + 9, 0, Math.PI * 2); context.fill(); context.globalAlpha = 1;
}

// One army, one icon: the unit its biggest owner has most of.
export function drawArmy(context, { group, x, y }, artFor, threat) {
  const size = armyDiameter(group.count), R = size / 2, ring = Math.min(7, Math.max(2.5, size * .07));
  const lead = leadShare(group), colour = actorColour(lead.colour), seen = group.side === SEEN;
  if (threat) glow(context, x, y, R, 'rgba(255,50,30,.75)', 1);
  else if (group.side === OWN && group.count >= HALO_MEN) glow(context, x, y, R, colour, .5);
  if (seen) context.globalAlpha = .62;
  face(context, x, y, R, lead.kind >= 0 ? artFor(lead.kind) : null, '#1d1812', colour);
  context.lineWidth = ring + 2; context.strokeStyle = '#17130f';
  context.beginPath(); context.arc(x, y, R - ring / 2 + 1, 0, Math.PI * 2); context.stroke();
  context.lineWidth = ring;
  if (seen) context.setLineDash([4, 3]);
  rim(context, group, x, y, R - ring / 2);
  context.setLineDash([]); context.globalAlpha = 1;
  if (group.fighting > 0) swords(context, x + R * .72, y - R * .72, Math.max(16, R * .6));
  if (threat) {
    context.lineWidth = 2.5; context.strokeStyle = '#ff3b2a'; context.setLineDash([5, 3]);
    context.beginPath(); context.arc(x, y, R + 4, 0, Math.PI * 2); context.stroke(); context.setLineDash([]);
  }
  if (group.count > 1) plate(context, x, y + armyBox(group).above + plateSize(size) / 2 + 2, countText(group.count), plateSize(size), colour, group.side === OWN);
}

// Villagers, fishing ships and traders: a small dashed medallion, never an army.
export function drawWorkers(context, { group, x, y }, artFor) {
  const size = workerDiameter(group.count), lead = leadShare(group);
  face(context, x, y, size / 2, lead.kind >= 0 ? artFor(lead.kind) : null, '#524126');
  context.lineWidth = 2; context.setLineDash([4, 2]);
  rim(context, group, x, y, size / 2);
  context.setLineDash([]);
  if (group.count > 1) plate(context, x, y + size / 2 + 5 + plateSize(size) / 2, countText(group.count), plateSize(size), actorColour(lead.colour), group.side === OWN);
}

// Count plate under a symbol: dark parchment ink.
export function plate(context, x, y, text, font, edge, mine) {
  context.font = `bold ${font}px Georgia,serif`;
  context.textAlign = 'center'; context.textBaseline = 'middle';
  const w = context.measureText(text).width + 8, h = font + 5;
  context.beginPath(); context.roundRect(x - w / 2, y - h / 2, w, h, 3);
  context.fillStyle = 'rgba(22,16,9,.92)'; context.fill();
  context.lineWidth = 1; context.strokeStyle = edge; context.stroke();
  context.fillStyle = mine ? '#fff6d8' : '#ddd'; context.fillText(text, x, y + .5);
}

// The realm of a big foreign army, where the board has room for it.
const NAMED_MEN = 200;
export function nameArmies(context, symbols, space, realms) {
  let labels = 0;
  for (const { group, x, y, box } of symbols) {
    if (group.side === OWN || group.side === SEEN || group.count < NAMED_MEN) continue;
    const { owner, colour } = leadShare(group), text = realms.get(owner);
    if (!text) continue;
    context.font = 'italic bold 13px Georgia,serif';
    const half = context.measureText(text).width / 2 + 6;
    for (const at of [y - box.above - CLEAR - 9, y + box.below + CLEAR + 9]) {
      const rect = [x - half, at - 9, x + half, at + 9];
      if (!space.free(...rect)) continue;
      space.take(...rect, -4, 'name');
      context.textAlign = 'center'; context.textBaseline = 'middle';
      context.fillStyle = 'rgba(250,244,228,.92)'; context.fillRect(x - half, at - 9, half * 2, 18);
      context.lineWidth = 1.5; context.strokeStyle = actorColour(colour); context.strokeRect(x - half, at - 9, half * 2, 18);
      context.fillStyle = '#1d140a'; context.fillText(text, x, at + .5);
      labels++;
      break;
    }
  }
  return labels;
}

// Your settlements as circles: a hostile group inside one is a raider.
export function homeIndex(homes) {
  const cells = new Map(), cell = x => Math.floor(x / 64);
  for (const home of homes) {
    const { x, y, r } = home;
    for (let i = cell(x - r); i <= cell(x + r); i++) for (let j = cell(y - r); j <= cell(y + r); j++) {
      const key = i * 65536 + j;
      (cells.get(key) ?? cells.set(key, []).get(key)).push(home);
    }
  }
  return ({ x, y }) => cells.get(cell(x) * 65536 + cell(y))?.some(home =>
    (x - home.x) ** 2 + (y - home.y) ** 2 < home.r ** 2) ?? false;
}
