import { trainingKinds, unitKind } from '/interface/menu/catalog.js';
import { actorColour } from '/minimap.js';
import { ARMY_CELL } from '/navigation/landscape/groups.js';

const GREY = '#8a8a8a';

// Command buttons retain the General portrait. Map hosts use compact ink silhouettes.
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
  if (!art) {
    context.save(); context.translate(x, y); context.scale(size / 28, size / 28);
    context.fillStyle = '#ffedbf'; context.fill(glyphs.shield); context.restore();
  }
  context.lineWidth = size * .07; context.strokeStyle = colour; context.stroke(rim);
}

const glyphs = {
  ship: new Path2D('M-8 2H8L4 6H-5ZM-2 0V-8L6 0Z'),
  shield: new Path2D('M-6 -5L0 -7L6 -5V0Q6 5 0 8Q-6 5 -6 0Z'),
  horse: new Path2D('M-5 7L0 -2L-6 1L-8 -2L-2 -7V-9Q8 -6 6 7Z'),
  bow: new Path2D('M-6 -7Q9 0 -6 7Q3 0 -6 -7M-7 -1H4V-3L8 0L4 3V1H-7Z'),
  siege: new Path2D('M-7 -2H7V2H-7ZM-5 -3L4 -8L6 -5L-2 -3ZM-6 3H-2V7H-6ZM2 3H6V7H2Z'),
};
function host(context, x, y, size, group, rim, art, u) {
  context.save(); context.translate(x, y); context.scale(u, u);
  context.beginPath(); context.arc(0, 0, size / 2, 0, Math.PI * 2);
  context.fillStyle = 'rgba(22,16,9,.92)'; context.fill();
  context.lineWidth = 2.5; context.strokeStyle = rim; context.stroke();
  context.scale(size / 28, size / 28);
  if (art) context.drawImage(art, -8, -8, 16, 16);
  else {
    const name = unitKind(group.kind);
    const glyph = group.type & 4 ? 'ship' : /Archer|Skirmisher|Crossbow|Arbalester/.test(name) ? 'bow'
      : /Knight|Scout|Camel|Caval|Paladin|Hussar/.test(name) ? 'horse'
      : /Ram|Onager|Mangonel|Scorpion|Cannon|Trebuchet/.test(name) ? 'siege' : 'shield';
    context.fillStyle = '#fff6d8'; context.fill(glyphs[glyph]);
  }
  context.restore();
}

// Diameter in CSS pixels by men; 20 is the floor. Other realms draw one tier smaller.
const DIAMETERS = [20, 26, 32, 38];
const TIER_MEN = [0, 400, 1500, 5000];
export const HALO_MEN = 1500;
export const NAMED = 2;
export function armyDiameter(count, mine) {
  let tier = TIER_MEN.findLastIndex(men => count >= men);
  if (!mine) tier = Math.max(0, tier - 1);
  return DIAMETERS[tier];
}

const countText = count => count >= 1000 ? `${(Math.floor(count / 100) / 10).toFixed(1)}k` : String(count);

// Count plate under a symbol: dark parchment ink.
function drawPlate(context, x, y, text, size, rim, mine, u) {
  const font = Math.max(10, size * .28) * u;
  context.font = `bold ${font}px Georgia,serif`;
  context.textAlign = 'center'; context.textBaseline = 'middle';
  const w = context.measureText(text).width + 8 * u, h = font + 5 * u;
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

const dotSteps = [[0, 0]];
for (const r of [16, 32, 48, 64]) {
  dotSteps.push([-r, 0], [r, 0], [0, -r], [0, r], [-r, -r], [r, -r], [-r, r], [r, r]);
}

// One symbol per army at its centroid, biggest first so they win the space.
// Yours is in colour; other rims are grey and a tier smaller. Armies under
// 100 men are dots, and your two biggest on screen carry a name.
export function drawUnits(context, groups, project, width, height, scale, space, artFor, scouts, workers, continent, map) {
  const picks = [], dots = [], named = [];
  let representedUnits = 0;
  const u = 1 / scale;
  for (const group of groups) {
    const [x, y] = project(group.world);
    if (!(x >= 0 && y >= 0 && x < width && y < height)) continue;
    representedUnits += group.count;
    const px = x * scale, py = y * scale, mine = group.friendly;
    if (group.dot || (continent && group.count < HALO_MEN)) { dots.push({ group, px, py }); continue; }
    const size = armyDiameter(group.count, mine), fs = Math.max(10, size * .28);
    const label = mine && named.length < NAMED ? `Your host · ${countText(group.count)}` : '';
    context.font = `italic bold ${13 * u}px Georgia,serif`;
    const halfName = label ? context.measureText(label).width * scale / 2 + 8 : 0;
    const rect = ([dx, dy], name) => {
      const half = Math.max(size / 2 + 3, group.count >= 1000 ? 20 : 14, name ? halfName : 0);
      return [px + dx - half, py + dy - size * .5 - (name ? 26 : 3),
        px + dx + half, py + dy + size * .53 + fs * 1.5 + 4];
    };
    // A HUD reservation may cover the centroid even on an empty map.
    // Avoid spreading entire stacks of opponents around occupied towns.
    const options = mine || space.owner(...rect(centre[0], false)) === -1 ? steps : centre;
    const place = name => options.find(step => {
      const box = rect(step, name);
      return box[0] >= 0 && box[1] >= 0 && box[2] <= width * scale
        && box[3] <= height * scale && space.free(...box);
    });
    const namedSpot = label && place(true);
    const step = namedSpot || place(false);
    if (!step) { dots.push({ group, px, py }); continue; }
    space.take(...rect(step, namedSpot), -2);
    const sx = x + step[0] * u, sy = y + step[1] * u, colour = actorColour(group.colour);
    const rim = mine ? colour : GREY, art = group.kind >= trainingKinds.length ? artFor(group.kind) : null;
    if (mine && group.count >= HALO_MEN) {
      const halo = context.createRadialGradient(sx, sy, size * .4 * u, sx, sy, (size * .5 + 7) * u);
      halo.addColorStop(0, colour); halo.addColorStop(1, 'transparent');
      context.globalAlpha = .5; context.fillStyle = halo;
      context.beginPath(); context.arc(sx, sy, (size * .5 + 7) * u, 0, Math.PI * 2); context.fill();
      context.globalAlpha = 1;
    }
    host(context, sx, sy, size, group, rim, art, u);
    drawPlate(context, sx, sy + (size * .53 + fs * .7) * u, countText(group.count), size, rim, mine, u);
    if (namedSpot) named.push({ text: label, sx, sy, size, colour });
    picks.push({ x: sx, y: sy, count: group.count, kind: group.kind, class: group.type, art: !!art, hostile: !mine, world: group.world });
  }
  let labels = 0;
  for (const { text, sx, sy, size, colour } of named) {
    const ly = sy / u - size * .5 - 14;
    drawName(context, sx, ly * u, text, colour, u);
    labels++;
  }
  // At world scale a whole town may project to a few pixels. Keep one
  // representative per side and category in each screen cell, largest first.
  const occupied = new Set(), spacing = continent ? 128 : map ? 96 : 64;
  function dot(group, px, py) {
    const mine = group.friendly;
    const key = ((Math.floor(px / spacing) * 4096 + Math.floor(py / spacing)) * 8 + (continent ? 0 : group.type) + Number(mine));
    if (occupied.has(key)) return;
    for (const [dx, dy] of dotSteps) {
      const cx = px + dx, cy = py + dy;
      if (cx < 4 || cy < 4 || cx > width * scale - 4 || cy > height * scale - 4) continue;
      if (!space.free(cx - 4, cy - 4, cx + 4, cy + 4)) continue;
      space.take(cx - 4, cy - 4, cx + 4, cy + 4, -2);
      occupied.add(key);
      const x = cx * u, y = cy * u;
      context.beginPath(); context.arc(x, y, 3 * u, 0, Math.PI * 2);
      context.fillStyle = mine ? actorColour(group.colour) : GREY; context.fill();
      context.lineWidth = u; context.strokeStyle = group.type & 2 ? '#f5db94' : '#17130f'; context.stroke();
      picks.push({ x, y, count: group.count, kind: group.kind, class: group.type, art: false, hostile: !mine, world: group.world });
      return;
    }
  }
  for (const { group, px, py } of dots) dot(group, px, py);
  for (const list of [scouts, workers]) for (const group of list) {
    const [x, y] = project(group.world);
    if (x >= 0 && y >= 0 && x < width && y < height) {
      representedUnits += group.count;
      dot(group, x * scale, y * scale);
    }
  }
  return { picks, representedUnits, labels };
}


// A fight is armies of different realms close enough to be in contact: their
// centroids lie within NEAR tiles. The actor stream carries no alliances or
// orders, so contact is the signal; a badge needs MIN_MEN across all sides.
const NEAR = ARMY_CELL;
const MIN_MEN = 15;


// Armies are binned in NEAR-tile cells, so each one meets only its 3 x 3 neighbours.
export function findFights(groups) {
  const bins = new Map();
  const key = (cx, cy) => cx * 100003 + cy;
  groups.forEach((group, index) => {
    const k = key(Math.floor(group.world[0] / NEAR), Math.floor(group.world[1] / NEAR));
    (bins.get(k) ?? bins.set(k, []).get(k)).push(index);
  });
  const parent = groups.map((_, index) => index);
  const find = i => { while (parent[i] !== i) { parent[i] = parent[parent[i]]; i = parent[i]; } return i; };
  groups.forEach((group, index) => {
    const cx = Math.floor(group.world[0] / NEAR), cy = Math.floor(group.world[1] / NEAR);
    for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
      for (const other of bins.get(key(cx + dx, cy + dy)) ?? []) {
        const rival = groups[other];
        if (other <= index || rival.owner === group.owner) continue;
        if (Math.hypot(rival.world[0] - group.world[0], rival.world[1] - group.world[1]) > NEAR) continue;
        const a = find(index), b = find(other);
        if (a !== b) parent[Math.max(a, b)] = Math.min(a, b);
      }
    }
  });
  const crowds = new Map();
  groups.forEach((group, index) => {
    const root = find(index);
    (crowds.get(root) ?? crowds.set(root, []).get(root)).push(group);
  });
  const fights = [];
  for (const crowd of crowds.values()) {
    const sides = new Map();
    for (const group of crowd) {
      const side = sides.get(group.owner) ?? { owner: group.owner, colour: group.colour, count: 0, friendly: false };
      side.count += group.count; side.friendly ||= group.friendly;
      sides.set(group.owner, side);
    }
    const total = crowd.reduce((sum, group) => sum + group.count, 0);
    if (sides.size < 2 || total < MIN_MEN) continue;
    const ranked = [...sides.values()].sort((a, b) => b.count - a.count || a.owner - b.owner);
    fights.push({
      x: crowd.reduce((sum, group) => sum + group.world[0] * group.count, 0) / total,
      y: crowd.reduce((sum, group) => sum + group.world[1] * group.count, 0) / total,
      sides: ranked.slice(0, 2), more: ranked.length - 2, total,
      yours: ranked.some(side => side.friendly),
    });
  }
  return fights.sort((a, b) => b.total - a.total || a.x - b.x || a.y - b.y);
}

function swords(context, x, y, s) {
  context.save(); context.translate(x, y); context.lineCap = 'round';
  for (const turn of [-.785, .785]) {
    context.save(); context.rotate(turn);
    context.strokeStyle = '#fff6e0'; context.lineWidth = s * .13;
    context.beginPath(); context.moveTo(0, -s * .5); context.lineTo(0, s * .3); context.stroke();
    context.strokeStyle = '#e2b54a'; context.lineWidth = s * .12;
    context.beginPath(); context.moveTo(-s * .17, s * .22); context.lineTo(s * .17, s * .22); context.stroke();
    context.restore();
  }
  context.restore();
}

// Red disc with crossed swords at the centre of each fight, a plate with both
// sides' men under it, larger when you are in it. The disc takes its
// space before army symbols, so a fight is never hidden under one.
export function drawFights(context, fights, project, width, height, scale, space, continent) {
  const u = 1 / scale;
  let drawn = 0;
  for (const fight of fights) {
    let [x, y] = project([fight.x, fight.y]);
    if (!(x >= 0 && y >= 0 && x < width && y < height)) continue;
    const radius = fight.yours ? 11 : 9;
    if (continent && fight.total < 40) continue;
    const [a, b] = fight.sides;
    const text = `${countText(a.count)} vs ${countText(b.count)}${fight.more > 0 ? ` +${fight.more}` : ''}`;
    context.font = `bold ${11 * u}px Georgia,serif`;
    const half = context.measureText(text).width * scale / 2 + 5;
    const px = x * scale, py = y * scale, reach = radius + 3;
    // Contacts often fall at the foot of a castle. Try its immediate
    // surroundings before omitting a badge on a crowded front.
    const offset = dotSteps.find(([dx, dy]) => {
      const left = px + dx - half, top = py + dy - reach;
      const right = px + dx + half, bottom = py + dy + radius + 22;
      if (left < 0 || top < 0 || right > width * scale || bottom > height * scale
        || !space.free(left, top, right, bottom)) return false;
      space.take(left, top, right, bottom, -3);
      return true;
    });
    if (!offset) continue;
    x += offset[0] * u; y += offset[1] * u;
    const r = radius * u;
    context.beginPath(); context.arc(x, y, r, 0, Math.PI * 2);
    context.fillStyle = fight.yours ? '#c81e12' : '#a12719'; context.fill();
    context.lineWidth = 2.2 * u; context.strokeStyle = '#fff1c8'; context.stroke();
    swords(context, x, y, r * 1.55);
    context.textAlign = 'center'; context.textBaseline = 'middle';
    const w = half * 2 * u, h = 15 * u, top = y + r + 3 * u;
    context.fillStyle = 'rgba(20,10,6,.9)'; context.fillRect(x - w / 2, top, w, h);
    context.fillStyle = actorColour(a.colour); context.fillRect(x - w / 2, top, 3 * u, h);
    context.fillStyle = actorColour(b.colour); context.fillRect(x + w / 2 - 3 * u, top, 3 * u, h);
    context.fillStyle = '#fff'; context.fillText(text, x, top + h / 2 + .5 * u);
    drawn++;
  }
  return drawn;
}
