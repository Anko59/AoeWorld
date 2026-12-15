import { actorColour } from '/minimap.js';
import { ARMY_CELL } from '/navigation/landscape/groups.js';

const GREY = '#8a8a8a';

// `look.grey` desaturates the portrait and `look.rim` replaces the owner colour on the rim.
export function drawPortraitToken(context, x, y, size, type, colour, art, look = {}) {
  const sea = type & 4, economy = type & 2;
  const w = size * .5, h = size * (sea ? .4 : .44);
  const rim = new Path2D();
  if (look.medallion) {
    rim.arc(x, y, w, 0, Math.PI * 2);
  } else if (sea) {
    rim.moveTo(x - w * .75, y - h);
    rim.lineTo(x + w * .75, y - h);
    rim.lineTo(x + w, y - h * .2);
    rim.lineTo(x + w * .67, y + h);
    rim.lineTo(x - w * .67, y + h);
    rim.lineTo(x - w, y - h * .2);
    rim.closePath();
  } else if (economy) {
    rim.arc(x, y, h, 0, Math.PI * 2);
  } else {
    rim.moveTo(x - w, y - h); rim.lineTo(x + w, y - h);
    rim.lineTo(x + w, y + h * .4);
    rim.quadraticCurveTo(x + w, y + h * .75, x, y + h * 1.2);
    rim.quadraticCurveTo(x - w, y + h * .75, x - w, y + h * .4);
    rim.closePath();
  }
  context.fillStyle = economy ? '#524126' : sea ? '#1c3140' : '#211b16';
  context.strokeStyle = '#17130f';
  context.lineWidth = size * .16;
  context.stroke(rim); context.fill(rim);

  if (art) {
    const draw = look.medallion ? size / Math.min(art.width, art.height) : Math.min(w * (sea ? 1.82 : 1.72) / art.width, h * 1.8 / art.height);
    const wide = art.width * draw, high = art.height * draw;
    context.save();
    context.clip(rim);
    context.fillStyle = look.grey ? GREY : colour; context.fill(rim);
    context.imageSmoothingEnabled = true;
    context.imageSmoothingQuality = 'high';
    if (look.grey) context.filter = 'grayscale(1) brightness(.85)';
    context.drawImage(art, x - wide / 2, y - high / 2, wide, high);
    if (look.grey) {
      context.filter = 'none';
      context.fillStyle = 'rgba(230,228,220,.35)';
      context.fill(rim);
    }
    context.restore();
  } else {
    // Readable category silhouettes while the pack loads or when art is absent.
    const s = size * .22;
    context.save();
    context.beginPath();
    if (sea) {
      context.moveTo(x - s, y + s * .35); context.lineTo(x + s, y + s * .35);
      context.lineTo(x + s * .65, y + s * .7); context.lineTo(x - s * .55, y + s * .7);
      context.closePath();
      context.moveTo(x - s * .2, y + s * .1); context.lineTo(x - s * .2, y - s);
      context.lineTo(x + s * .65, y + s * .1); context.closePath();
    } else if (economy) {
      context.arc(x, y - s * .47, s * .34, 0, Math.PI * 2);
      context.moveTo(x + s * .65, y + s * .7);
      context.arc(x, y + s * .7, s * .65, Math.PI * 2, Math.PI, true);
      context.closePath();
    } else {
      context.moveTo(x - s, y + s); context.lineTo(x + s, y - s);
      context.moveTo(x - s, y - s); context.lineTo(x + s, y + s);
      context.lineWidth = size * .09;
      context.lineCap = 'round';
      context.strokeStyle = '#ffedbf'; context.stroke();
    }
    context.fillStyle = '#ffedbf'; context.fill();
    context.restore();
  }
  // The owner colour is legible even on hulls with little player-colour art.
  context.lineWidth = Math.max(look.medallion ? 2.5 : 1, size * .07);
  context.strokeStyle = look.rim ?? colour;
  if (economy) context.setLineDash([size * .18, size * .07]);
  context.stroke(rim);
  context.setLineDash([]);
}

// Diameter in CSS pixels by men; 28 is the floor. Other realms draw one tier smaller.
const DIAMETERS = [28, 38, 52, 68];
const TIER_MEN = [0, 400, 1500, 5000];
export const HALO_MEN = 1500;
export const NAMED = 5;
export function armyDiameter(count, mine) {
  let tier = TIER_MEN.findLastIndex(men => count >= men);
  if (!mine) tier = Math.max(0, tier - 1);
  return DIAMETERS[tier];
}

const countText = count => count >= 1000 ? `${(Math.floor(count / 100) / 10).toFixed(1)}k` : String(count);

// Count plate under a symbol: dark for your armies, grey for others.
function drawPlate(context, x, y, text, size, rim, mine, u) {
  const font = Math.max(10, size * .28) * u;
  context.font = `bold ${font}px Georgia,serif`;
  context.textAlign = 'center'; context.textBaseline = 'middle';
  const w = context.measureText(text).width + 8 * u, h = font + 5 * u;
  context.beginPath(); context.roundRect(x - w / 2, y - h / 2, w, h, 3 * u);
  context.fillStyle = mine ? 'rgba(27,20,12,.9)' : 'rgba(60,60,60,.78)'; context.fill();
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
const steps = [[0, 0]];
for (const ring of [1, 2]) for (const dy of [0, -1, 1, -2, 2]) for (const dx of [0, -1, 1, -2, 2]) {
  if (Math.max(Math.abs(dx), Math.abs(dy)) === ring) steps.push([dx * STEP, dy * STEP]);
}

const dotSteps = [[0, 0]];
for (const r of [16, 32, 48, 64]) {
  dotSteps.push([-r, 0], [r, 0], [0, -r], [0, r], [-r, -r], [r, -r], [-r, r], [r, r]);
}

// One symbol per army at its centroid, biggest first so they win the space.
// Yours is in colour; every other realm is grey and a tier smaller. Armies under
// 100 men are dots, and the five biggest on screen carry a name.
export function drawUnits(context, groups, project, width, height, scale, space, artFor, realms, scouts, workers, continent) {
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
    const label = named.length < NAMED
      ? `${mine ? 'Your host' : realms.get(group.owner) ?? 'Unknown realm'} · ${countText(group.count)}` : '';
    context.font = `italic bold ${13 * u}px Georgia,serif`;
    const halfName = label ? context.measureText(label).width * scale / 2 + 8 : 0;
    const rect = ([dx, dy], name) => {
      const half = Math.max(size / 2 + 3, name ? halfName : 0);
      return [px + dx - half, py + dy - size * .5 - (name ? 26 : 3),
        px + dx + half, py + dy + size * .53 + fs * 1.5 + 4];
    };
    const place = name => steps.find(step => {
      const box = rect(step, name);
      return box[0] >= 0 && box[1] >= 0 && box[2] <= width * scale
        && box[3] <= height * scale && space.free(...box);
    });
    const namedSpot = label && place(true);
    const step = namedSpot || place(false);
    if (!step) { dots.push({ group, px, py }); continue; }
    space.take(...rect(step, namedSpot), -2);
    const sx = x + step[0] * u, sy = y + step[1] * u, colour = actorColour(group.colour);
    const rim = mine ? colour : GREY, art = artFor(group.kind);
    if (mine && group.count >= HALO_MEN) {
      const halo = context.createRadialGradient(sx, sy, size * .4 * u, sx, sy, (size * .5 + 7) * u);
      halo.addColorStop(0, colour); halo.addColorStop(1, 'transparent');
      context.globalAlpha = .5; context.fillStyle = halo;
      context.beginPath(); context.arc(sx, sy, (size * .5 + 7) * u, 0, Math.PI * 2); context.fill();
      context.globalAlpha = 1;
    }
    drawPortraitToken(context, sx, sy, size * u, group.type, colour, art, { grey: !mine, rim, medallion: true });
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
  const occupied = new Set(), spacing = continent ? 128 : 48;
  function dot(group, px, py) {
    const mine = group.friendly;
    const key = ((Math.floor(px / spacing) * 4096 + Math.floor(py / spacing)) * 8 + (continent ? 0 : group.type) + Number(mine));
    if (occupied.has(key)) return;
    occupied.add(key);
    for (const [dx, dy] of dotSteps) {
      const cx = px + dx, cy = py + dy;
      if (cx < 4 || cy < 4 || cx > width * scale - 4 || cy > height * scale - 4) continue;
      if (!space.free(cx - 4, cy - 4, cx + 4, cy + 4)) continue;
      space.take(cx - 4, cy - 4, cx + 4, cy + 4, -2);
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
// sides' men under it, and two rings when you are in it. The disc takes its
// space before army symbols, so a fight is never hidden under one.
export function drawFights(context, fights, project, width, height, scale, space, continent) {
  const u = 1 / scale;
  let drawn = 0;
  for (const fight of fights) {
    const [x, y] = project([fight.x, fight.y]);
    if (!(x >= 0 && y >= 0 && x < width && y < height)) continue;
    const radius = .75 * Math.max(12, Math.min(34, 2 * Math.sqrt(fight.total)));
    if (continent) {
      if (fight.total < 40) continue;
      const r = radius * 3.4 * u;
      const heat = context.createRadialGradient(x, y, 0, x, y, r);
      heat.addColorStop(0, 'rgba(255,220,120,.9)');
      heat.addColorStop(.35, 'rgba(255,80,20,.6)');
      heat.addColorStop(1, 'rgba(200,0,0,0)');
      context.save(); context.globalCompositeOperation = 'lighter';
      context.fillStyle = heat; context.fillRect(x - r, y - r, r * 2, r * 2);
      context.restore(); drawn++;
      continue;
    }
    const px = x * scale, py = y * scale, reach = fight.yours ? radius + 15 : radius + 3;
    const rect = [px - reach, py - reach, px + reach, py + radius + 22];
    const under = space.owner(...rect);
    if (under !== undefined && under < 0 && under !== -2) continue;
    space.take(...rect, -3);
    const r = radius * u;
    context.beginPath(); context.arc(x, y, r, 0, Math.PI * 2);
    context.fillStyle = fight.yours ? '#c81e12' : '#7a1d14'; context.fill();
    context.lineWidth = 2.2 * u; context.strokeStyle = '#fff1c8'; context.stroke();
    swords(context, x, y, r * 1.2);
    if (fight.yours) {
      for (const ring of [1, 2]) {
        context.strokeStyle = `rgba(255,60,30,${.8 - ring * .25})`; context.lineWidth = 2 * u;
        context.beginPath(); context.arc(x, y, r + ring * 7 * u, 0, Math.PI * 2); context.stroke();
      }
    }
    const [a, b] = fight.sides;
    const text = `${countText(a.count)} vs ${countText(b.count)}${fight.more > 0 ? ` +${fight.more}` : ''}`;
    context.font = `bold ${11 * u}px Georgia,serif`;
    context.textAlign = 'center'; context.textBaseline = 'middle';
    const w = context.measureText(text).width + 10 * u, h = 15 * u, top = y + r + 3 * u;
    context.fillStyle = 'rgba(20,10,6,.9)'; context.fillRect(x - w / 2, top, w, h);
    context.fillStyle = actorColour(a.colour); context.fillRect(x - w / 2, top, 3 * u, h);
    context.fillStyle = actorColour(b.colour); context.fillRect(x + w / 2 - 3 * u, top, 3 * u, h);
    context.fillStyle = '#fff'; context.fillText(text, x, top + h / 2 + .5 * u);
    drawn++;
  }
  return drawn;
}
