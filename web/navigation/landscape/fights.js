import { actorColour } from '/minimap.js';

// A fight is where soldiers trade blows with an enemy, with everybody standing
// within NEAR tiles of them. Contact alone is no fight: two allied armies, or
// two realms that merely stand close, show no badge. The client marks each
// soldier that is hitting a foe. A skirmish of two men gets a small marker, a
// battle the full badge with both sides.
export const NEAR = 24;
const MIN_MEN = 2;
export const BATTLE_MEN = 15;

export const countText = count => count >= 1000 ? `${(Math.floor(count / 100) / 10).toFixed(1)}k` : String(count);

// `cells` are the soldier cells of groups.js; `teamOf` names the alliance
// network of an owner, and allies are one side. Returns items of the grouping rule.
export function findFights(cells, teamOf = owner => owner) {
  const seeds = cells.filter(cell => cell.fighting > 0);
  if (!seeds.length) return [];
  const key = (x, y) => Math.floor(x / NEAR) * 100003 + Math.floor(y / NEAR);
  const bins = new Map();
  for (const seed of seeds) {
    const at = key(seed.x, seed.y);
    (bins.get(at) ?? bins.set(at, []).get(at)).push(seed);
  }
  const near = ({ x, y }) => {
    const found = [];
    for (let dx = -NEAR; dx <= NEAR; dx += NEAR) for (let dy = -NEAR; dy <= NEAR; dy += NEAR) {
      for (const seed of bins.get(key(x + dx, y + dy)) ?? []) if (Math.hypot(seed.x - x, seed.y - y) <= NEAR) found.push(seed);
    }
    return found;
  };
  // Blows struck side by side are one fight.
  const fightOf = new Map(), fights = [];
  for (const seed of seeds) {
    if (fightOf.has(seed)) continue;
    const fight = { sides: [], count: 0, x: 0, y: 0 }, open = [seed];
    fights.push(fight); fightOf.set(seed, fight);
    while (open.length) for (const next of near(open.pop())) {
      if (!fightOf.has(next)) { fightOf.set(next, fight); open.push(next); }
    }
  }
  for (const cell of cells) {
    const fight = fightOf.get(cell) ?? fightOf.get(near(cell)[0]);
    if (!fight) continue;
    const { owner, colour } = cell.shares[0];
    addSide(fight, { team: teamOf(owner), owner, colour, count: cell.count, lead: cell.count, own: cell.side === 0 });
    fight.count += cell.count; fight.x += cell.x * cell.count; fight.y += cell.y * cell.count;
  }
  return fights.filter(fight => fight.sides.length > 1 && fight.count >= MIN_MEN).map(fight =>
    ({ ...fight, x: fight.x / fight.count, y: fight.y / fight.count, weight: fight.count, side: 0 }));
}

// A side takes the colour of the biggest part of it.
function addSide(fight, side) {
  const held = fight.sides.find(({ team }) => team === side.team);
  if (!held) { fight.sides.push({ ...side }); return; }
  held.count += side.count; held.own ||= side.own;
  if (side.lead > held.lead) { held.lead = side.lead; held.owner = side.owner; held.colour = side.colour; }
}

export const fightRule = {
  open: fight => ({ count: fight.count, sides: fight.sides.map(side => ({ ...side })) }),
  join(group, other) { group.count += other.count; for (const side of other.sides) addSide(group, side); },
};

// The text, size and room of a badge: a red disc with crossed swords and a
// plate with both sides' men. It grows with the men and is larger when yours.
export function fightBadge(fight) {
  const sides = [...fight.sides].sort((a, b) => b.count - a.count || a.owner - b.owner);
  const yours = sides.some(side => side.own), more = sides.length - 2;
  const r = fight.count < BATTLE_MEN ? (yours ? 9 : 8)
    : (yours ? 11 : 9) * (2 + Math.min(1, Math.sqrt(fight.count / 2500)));
  const text = `${countText(sides[0].count)} vs ${countText(sides[1].count)}${more > 0 ? ` +${more}` : ''}`;
  const half = Math.max(r + 3, text.length * 3.4 + 8);
  return { r, text, a: sides[0], b: sides[1], yours, box: { half, above: r + 3, below: r + 20 } };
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

// The context is in CSS px here and in every drawing function of the board.
export function drawFight(context, { group, x, y }) {
  const { r, text, a, b, yours, box: { half } } = fightBadge(group);
  context.beginPath(); context.arc(x, y, r, 0, Math.PI * 2);
  context.fillStyle = yours ? '#c81e12' : '#a12719'; context.fill();
  context.lineWidth = 2.2; context.strokeStyle = '#fff1c8'; context.stroke();
  swords(context, x, y, r * 1.55);
  context.font = 'bold 11px Georgia,serif';
  context.textAlign = 'center'; context.textBaseline = 'middle';
  const top = y + r + 3;
  context.fillStyle = 'rgba(20,10,6,.9)'; context.fillRect(x - half, top, half * 2, 15);
  context.fillStyle = actorColour(a.colour); context.fillRect(x - half, top, 3, 15);
  context.fillStyle = actorColour(b.colour); context.fillRect(x + half - 3, top, 3, 15);
  context.fillStyle = '#fff'; context.fillText(text, x, top + 8);
}
