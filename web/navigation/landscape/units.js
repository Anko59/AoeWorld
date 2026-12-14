import { actorColour } from '/minimap.js';

const GREY = '#8a8a8a';

// `look.grey` desaturates the portrait and `look.rim` replaces the owner colour on the rim.
export function drawPortraitToken(context, x, y, size, type, colour, art, look = {}) {
  const sea = type & 4, economy = type & 2;
  const w = size * .5, h = size * (sea ? .4 : .44);
  const rim = new Path2D();
  if (sea) {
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
    const draw = Math.min(w * (sea ? 1.82 : 1.72) / art.width, h * 1.8 / art.height);
    const wide = art.width * draw, high = art.height * draw;
    context.save();
    context.clip(rim);
    context.fillStyle = look.grey ? GREY : colour; context.fill(rim);
    context.imageSmoothingEnabled = true;
    context.imageSmoothingQuality = 'high';
    if (look.grey) context.filter = 'grayscale(1) brightness(.85)';
    context.drawImage(art, x - wide / 2, y - high / 2, wide, high);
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
  context.lineWidth = Math.max(1, size * .07);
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

// One symbol per army at its centroid, biggest first so they win the space.
// Yours is in colour; every other realm is grey and a tier smaller. Armies under
// 100 men are dots, and the five biggest on screen carry a name.
export function drawUnits(context, groups, project, width, height, scale, space, artFor, realms = new Map()) {
  const picks = [], dots = [], named = [];
  let representedUnits = 0;
  const u = 1 / scale;
  for (const group of [...groups].sort((a, b) => b.count - a.count)) {
    const [x, y] = project(group.world);
    if (!(x >= 0 && y >= 0 && x < width && y < height)) continue;
    representedUnits += group.count;
    const px = x * scale, py = y * scale, mine = group.friendly;
    if (group.dot) { dots.push({ group, x, y, px, py, mine }); continue; }
    const size = armyDiameter(group.count, mine), fs = Math.max(10, size * .28);
    const lead = named.length < NAMED ? 26 : 0; // room for the name above
    const rect = ([dx, dy]) => [px + dx - size / 2 - 3, py + dy - size * .5 - 3 - lead,
      px + dx + size / 2 + 3, py + dy + size * .53 + fs * 1.5 + 4];
    const spot = steps.find(([dx, dy]) => px + dx >= 0 && px + dx < width * scale
      && py + dy >= 0 && py + dy < height * scale && space.free(...rect([dx, dy])));
    const step = spot ?? steps[0];
    space.take(...rect(step), -2);
    const sx = x + step[0] * u, sy = y + step[1] * u, colour = actorColour(group.colour);
    const rim = mine ? colour : GREY, art = artFor(group.kind);
    if (mine && group.count >= HALO_MEN) {
      const halo = context.createRadialGradient(sx, sy, size * .4 * u, sx, sy, (size * .5 + 7) * u);
      halo.addColorStop(0, colour); halo.addColorStop(1, 'transparent');
      context.globalAlpha = .5; context.fillStyle = halo;
      context.beginPath(); context.arc(sx, sy, (size * .5 + 7) * u, 0, Math.PI * 2); context.fill();
      context.globalAlpha = 1;
    }
    drawPortraitToken(context, sx, sy, size * u, group.type, colour, art, { grey: !mine, rim });
    drawPlate(context, sx, sy + (size * .53 + fs * .7) * u, countText(group.count), size, rim, mine, u);
    if (spot && named.length < NAMED) named.push({ group, sx, sy, size, colour, mine });
    picks.push({ x: sx, y: sy, count: group.count, kind: group.kind, class: group.type, art: !!art, hostile: !mine, world: group.world });
  }
  let labels = 0;
  for (const { group, sx, sy, size, colour, mine } of named) {
    const text = `${mine ? 'Your host' : realms.get(group.owner) ?? 'Unknown realm'} · ${countText(group.count)}`;
    const ly = sy / u - size * .44 - 14;
    drawName(context, sx, ly * u, text, colour, u);
    labels++;
  }
  for (const { group, x, y, px, py, mine } of dots) {
    // A dot yields to other armies and to HUD, but shows over a place: a few men at a base.
    const under = space.owner(px - 4, py - 4, px + 4, py + 4);
    if (under !== undefined && under < 0) continue;
    space.take(px - 4, py - 4, px + 4, py + 4, -2);
    context.beginPath(); context.arc(x, y, 3 * u, 0, Math.PI * 2);
    context.fillStyle = mine ? actorColour(group.colour) : GREY; context.fill();
    context.lineWidth = u; context.strokeStyle = '#17130f'; context.stroke();
    picks.push({ x, y, count: group.count, kind: group.kind, class: group.type, art: false, hostile: !mine, world: group.world });
  }
  return { picks, representedUnits, labels };
}

