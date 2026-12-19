import { actorColour } from '/minimap.js';

// A fight is armies, patrols or lone soldiers of different alliance networks
// close enough to be in contact (their centroids lie within NEAR tiles), with
// at least one soldier trading blows with an enemy. Contact alone is no fight:
// two allied armies, or two realms that merely stand close, show no badge.
// The client marks each soldier that is hitting a foe in its actor record.
// Two men are enough: a skirmish gets a small marker, a battle the full badge
// with both sides.
const NEAR = 24;
const MIN_MEN = 2;
export const BATTLE_MEN = 15;

export const countText = count => count >= 1000 ? `${(Math.floor(count / 100) / 10).toFixed(1)}k` : String(count);

// Search offsets, in CSS pixels, around a point for the nearest free rectangle.
export const dotSteps = [[0, 0]];
for (const r of [16, 32, 48, 64]) {
  dotSteps.push([-r, 0], [r, 0], [0, -r], [0, r], [-r, -r], [r, -r], [-r, r], [r, r]);
}

// Groups are binned in NEAR-tile cells, so each one meets only its 3 x 3 neighbours.
// `teamOf` names the alliance network of an owner; allies are one side.
export function findFights(groups, teamOf = owner => owner) {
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
        if (other <= index || teamOf(rival.owner) === teamOf(group.owner)) continue;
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
    // One side per alliance network; its colour is its biggest member's.
    const sides = new Map();
    let blows = 0;
    for (const group of crowd) {
      const team = teamOf(group.owner);
      const side = sides.get(team) ?? { owner: group.owner, colour: group.colour, count: 0, friendly: false, lead: 0 };
      side.count += group.count; side.friendly ||= group.friendly;
      if (group.count > side.lead) { side.lead = group.count; side.owner = group.owner; side.colour = group.colour; }
      sides.set(team, side);
      blows += group.fighting ?? 0;
    }
    const total = crowd.reduce((sum, group) => sum + group.count, 0);
    if (sides.size < 2 || total < MIN_MEN || blows === 0) continue;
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

export function swords(context, x, y, s) {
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
// sides' men under it. A skirmish (under BATTLE_MEN men) is a small disc, a
// battle grows with its men and is larger when you are in it. Every fight in
// view is drawn: when its surroundings are full it overlaps rather than vanishes.
// The disc takes its space before army symbols, so a fight is never hidden under one.
export function placeFights(context, fights, project, width, height, scale, space, continent) {
  const u = 1 / scale;
  const placed = [];
  for (const fight of fights) {
    let [x, y] = project([fight.x, fight.y]);
    if (!(x >= 0 && y >= 0 && x < width && y < height)) continue;
    const skirmish = fight.total < BATTLE_MEN;
    const radius = skirmish ? (fight.yours ? 9 : 8)
      : (fight.yours ? 11 : 9) * (2 + Math.min(1, Math.sqrt(fight.total / 2500)));
    if (continent && fight.total < 40) continue;
    const [a, b] = fight.sides;
    const text = `${countText(a.count)} vs ${countText(b.count)}${fight.more > 0 ? ` +${fight.more}` : ''}`;
    context.font = `bold ${11 * u}px Georgia,serif`;
    const half = Math.max(radius + 3, context.measureText(text).width * scale / 2 + 5);
    const px = x * scale, py = y * scale, reach = radius + 3;
    // Contacts often fall at the foot of a castle. Try its immediate
    // surroundings, then draw in place on top of whatever is there.
    const offset = dotSteps.find(([dx, dy]) => {
      const left = px + dx - half, top = py + dy - reach;
      const right = px + dx + half, bottom = py + dy + radius + 22;
      if (left < 0 || top < 0 || right > width * scale || bottom > height * scale
        || !space.free(left, top, right, bottom)) return false;
      space.take(left, top, right, bottom, -3);
      return true;
    }) ?? [0, 0];
    x += offset[0] * u; y += offset[1] * u;
    placed.push({ x, y, r: radius * u, half, text, a, b, yours: fight.yours });
  }
  return placed;
}

// Painted after the army symbols so a battle is never hidden under one.
export function paintFights(context, placed, scale, picks = []) {
  const u = 1 / scale;
  for (const mark of placed) {
    const { r, half, text, a, b, yours } = mark;
    let { x, y } = mark;
    // A battle on top of an army pins its badge to the army's upper right, so the portraits stay readable.
    const host = picks.find(p => p.count > 1 && Math.hypot(p.x - x, p.y - y) < p.radius * .6);
    if (host) { x = host.x + host.radius; y = host.y - host.radius; }
    context.beginPath(); context.arc(x, y, r, 0, Math.PI * 2);
    context.fillStyle = yours ? '#c81e12' : '#a12719'; context.fill();
    context.lineWidth = 2.2 * u; context.strokeStyle = '#fff1c8'; context.stroke();
    swords(context, x, y, r * 1.55);
    context.font = `bold ${11 * u}px Georgia,serif`;
    context.textAlign = 'center'; context.textBaseline = 'middle';
    const w = half * 2 * u, h = 15 * u, top = y + r + 3 * u;
    context.fillStyle = 'rgba(20,10,6,.9)'; context.fillRect(x - w / 2, top, w, h);
    context.fillStyle = actorColour(a.colour); context.fillRect(x - w / 2, top, 3 * u, h);
    context.fillStyle = actorColour(b.colour); context.fillRect(x + w / 2 - 3 * u, top, 3 * u, h);
    context.fillStyle = '#fff'; context.fillText(text, x, top + h / 2 + .5 * u);
  }
}

export function drawFights(context, fights, project, width, height, scale, space, continent) {
  const placed = placeFights(context, fights, project, width, height, scale, space, continent);
  paintFights(context, placed, scale);
  return placed.length;
}
