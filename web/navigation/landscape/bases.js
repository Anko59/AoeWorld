import { buildingKinds, nativeEntry } from '/interface/menu/catalog.js';
import { actorColour } from '/minimap.js';
import { buildingSprite } from '/navigation/landscape/sprites.js';
import { countText } from '/navigation/landscape/fights.js';
import { grow } from '/navigation/landscape/layout/declutter.js';
import { FOE, OWN } from '/navigation/landscape/layout/group.js';
import { CLEAR } from '/navigation/landscape/space.js';

// Map zoom draws one symbol per settlement, by tier: capital, city, town and a
// village dot. A settlement is a set of connected 20-tile cells of one owner.
export const CAPITAL_MIN = 80;  // buildings: the main settlement of a realm above this is its capital
export const CITY_MIN = 220;
export const TOWN_MIN = 60;
const CELL = 20, STRIDE = 4096, ROW = 10;
const kindIndex = name => buildingKinds.indexOf(name);
const TOWN_CENTER = kindIndex('TownCenter'), HOUSE = kindIndex('House'), CASTLE = kindIndex('Castle');
// Roads, bridges, walls, gates and fish traps shape a place; they do not make it bigger.
const SKIP = new Set(['PalisadeWall', 'PalisadeGate', 'Bridge', 'StoneWall', 'StoneGate', 'Road', 'FishTrap'].map(kindIndex));

export const baseTier = (size, capital) => capital && size > CAPITAL_MIN ? 0 : size >= CITY_MIN ? 1 : size >= TOWN_MIN ? 2 : 3;

// Rows of ten: id, footprint x0 y0 x1 y1, kind, colour, owned, native id, owner.
export function groupBases(values) {
  const cells = new Map();
  for (let at = 0; at + ROW <= values.length; at += ROW) {
    let finite = true;
    for (let i = 0; i < ROW; i++) finite &&= Number.isFinite(values[at + i]);
    const kind = values[at + 5], owned = values[at + 7];
    if (!finite || (owned !== 0 && owned !== 1) || values[at + 3] <= values[at + 1]
      || !(buildingKinds[kind] || nativeEntry(1, kind)) || SKIP.has(kind)) continue;
    const x = (values[at + 1] + values[at + 3]) / 2, y = (values[at + 2] + values[at + 4]) / 2;
    const cx = Math.floor(x / CELL), cy = Math.floor(y / CELL), owner = values[at + 9];
    if (!(cx >= 0 && cx < STRIDE && cy >= 0 && cy < STRIDE)) continue;
    const key = (owner * STRIDE + cy) * STRIDE + cx;
    let cell = cells.get(key);
    if (!cell) {
      cell = { cx, cy, owner, key, colour: values[at + 6], owned, count: 0, x: 0, y: 0, main: Infinity, natives: new Map(), parent: null };
      cells.set(key, cell);
    }
    cell.count++; cell.x += x; cell.y += y;
    if (kind === TOWN_CENTER) cell.main = Math.min(cell.main, values[at]);
    if ((kind === TOWN_CENTER || kind === CASTLE || kind === HOUSE) && !cell.natives.has(kind)) cell.natives.set(kind, values[at + 8]);
  }
  const find = cell => {
    let root = cell;
    while (root.parent) root = root.parent;
    while (cell.parent) { const next = cell.parent; cell.parent = root; cell = next; }
    return root;
  };
  for (const cell of cells.values()) {
    for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
      const other = (dx || dy) && cells.get((cell.owner * STRIDE + cell.cy + dy) * STRIDE + cell.cx + dx);
      if (!other) continue;
      const a = find(cell), b = find(other);
      // The lower key stays the root so the result never depends on arrival order.
      if (a !== b) { if (a.key < b.key) b.parent = a; else a.parent = b; }
    }
  }
  const joined = new Map();
  for (const cell of cells.values()) {
    const root = find(cell);
    let base = joined.get(root);
    if (!base) {
      base = { owner: cell.owner, colour: cell.colour, owned: cell.owned, size: 0, x: 0, y: 0, main: Infinity, natives: new Map(), tier: 3 };
      joined.set(root, base);
    }
    base.size += cell.count; base.x += cell.x; base.y += cell.y; base.main = Math.min(base.main, cell.main);
    for (const [kind, native] of cell.natives) if (!base.natives.has(kind)) base.natives.set(kind, native);
  }
  const bases = [...joined.values()].map(base => { base.x /= base.size; base.y /= base.size; return base; })
    .sort((a, b) => a.owner - b.owner || b.size - a.size || a.x - b.x || a.y - b.y);
  // A realm's capital holds its first Town Center, or is its largest settlement.
  const capitals = new Map();
  for (const base of bases) {
    const held = capitals.get(base.owner);
    if (!held || base.main < held.main) capitals.set(base.owner, base);
  }
  for (const base of bases) {
    base.tier = baseTier(base.size, capitals.get(base.owner) === base);
    // Promote fortified villages before marker placement is ranked.
    base.markerTier = base.tier === 3 && (base.natives.has(CASTLE) || base.natives.has(TOWN_CENTER)) ? 1 : base.tier;
  }
  return bases;
}

const WIDTH = [92, 58, 30, 10];
const GLOW = 'rgba(255,236,170,';
const nativeOf = (base, tier) => (tier === 0 ? [CASTLE, TOWN_CENTER, HOUSE] : tier === 1 ? [TOWN_CENTER, HOUSE] : [HOUSE, TOWN_CENTER])
  .map(kind => ({ kind, native: base.natives.get(kind) })).find(({ native }) => native !== undefined);

// Settlements as items of the shared grouping rule. In the closer marker range
// a village with a castle or a Town Center shows it.
export const baseItems = (bases, markers) => bases.map((base, id) => {
  const tier = markers ? base.markerTier : base.tier;
  return { x: base.x, y: base.y, weight: base.size, count: base.size, side: base.owned ? OWN : FOE, places: 1, tier,
    shares: [{ owner: base.owner, colour: base.colour, weight: base.size, base, tier, id }] };
});

const better = (a, b) => a.tier < b.tier || (a.tier === b.tier && a.base.size > b.base.size);
export const baseRule = {
  open: item => ({ count: item.count, places: item.places, tier: item.tier, shares: item.shares.map(share => ({ ...share })) }),
  size: group => 2 * radius(group),
  join(group, other) {
    group.count += other.count; group.places += other.places; group.tier = Math.min(group.tier, other.tier);
    for (const share of other.shares) {
      // Each owner keeps its best site: the winner's is drawn and gone to.
      const held = group.shares.find(({ owner }) => owner === share.owner);
      if (!held) { group.shares.push({ ...share }); continue; }
      const weight = held.weight + share.weight;
      Object.assign(held, better(share, held) ? share : {}, { weight });
    }
  },
};
const radius = group => grow(WIDTH[group.tier] / 2, group.places);

// What a group of places shows: a village dot cannot displace a town or a
// fortified site; among the others the heaviest owner supplies the art.
function look(group) {
  if (group.look) return group.look;
  const owners = [...group.shares].sort((a, b) => b.weight - a.weight || a.owner - b.owner);
  const lead = owners.find(share => share.tier < 3) ?? owners[0];
  const landmark = lead.tier !== lead.base.tier;
  const { kind, native } = nativeOf(lead.base, landmark ? 0 : lead.tier) ?? { kind: HOUSE, native: -1 };
  return group.look = { lead, owners, kind, native, r: grow(WIDTH[lead.tier] / 2, group.places) };
}
const spriteOf = ({ lead, native }) => lead.tier === 3 ? null : buildingSprite(native, lead.base.colour);

export function baseBox(group) {
  const at = look(group), { lead, r } = at, sprite = spriteOf(at), ratio = sprite ? r * 2 / sprite.width : 0;
  const counted = group.count > 1, ground = lead.tier === 3 ? r : Math.max(r / 2, sprite ? (sprite.height - sprite.oy) * ratio : 0);
  return {
    half: Math.max(r + 2, counted ? 15 + countText(group.count).length * 3.5 : 0, sprite ? Math.max(sprite.ox, sprite.width - sprite.ox) * ratio : 0),
    above: lead.tier === 3 ? r : Math.max(r * 1.26, sprite ? sprite.oy * ratio : 0),
    below: ground + (counted ? 2 * PLAQUE : 2),
  };
}

// Draws the places in view, smallest first, and returns what a click can hit.
export function drawBases(context, symbols, portraitFor) {
  const drawn = [];
  for (const { group, x, y, box } of [...symbols].sort((a, b) => b.group.tier - a.group.tier)) {
    const at = look(group), { lead, owners, kind, native, r } = at, { base, tier } = lead, sprite = spriteOf(at);
    const colour = actorColour(lead.colour), w = r * 2, mixed = owners.length > 1;
    drawn.push({ id: lead.id, base, kind, native, sprite: !!sprite, x, y: y + (box.below - box.above) / 2, w: box.half * 2, h: box.above + box.below });
    if (tier === 3) {
      context.beginPath(); context.arc(x, y, r * .64, 0, Math.PI * 2);
      context.fillStyle = colour; context.fill();
      context.lineWidth = 1.2; context.strokeStyle = '#1b130a'; context.stroke();
      if (mixed) shareRing(context, owners, 2.6, (a, b) => context.arc(x, y, r * .64, a, b));
      if (group.count > 1) plaque(context, x, y + box.below - PLAQUE, countText(group.count), group.side === OWN);
      continue;
    }
    if (tier === 0) {
      const glow = context.createRadialGradient(x, y, 4, x, y, w * .75);
      glow.addColorStop(0, `${GLOW}.7)`); glow.addColorStop(1, `${GLOW}0)`);
      context.fillStyle = glow; context.beginPath(); context.ellipse(x, y, w * .75, w * .42, 0, 0, Math.PI * 2); context.fill();
    }
    const mine = group.side === OWN;
    context.globalAlpha = .58; context.fillStyle = colour;
    context.beginPath(); context.ellipse(x, y, r, r / 2, 0, 0, Math.PI * 2); context.fill(); context.globalAlpha = 1;
    context.lineWidth = mine ? 2.5 : 1.5; context.strokeStyle = mine ? '#fff2a8' : '#1b130a'; context.stroke();
    if (mixed) shareRing(context, owners, 3.2, (a, b) => context.ellipse(x, y, r, r / 2, 0, a, b));
    if (sprite) {
      const s = w / sprite.width;
      context.drawImage(sprite.canvas, x - sprite.ox * s, y - sprite.oy * s, w, sprite.height * s);
    } else {
      const icon = portraitFor(kind);
      if (icon) context.drawImage(icon, x - w * .35, y - w * .62, w * .7, w * .7);
    }
    if (group.count > 1) plaque(context, x, y + box.below - PLAQUE, countText(group.count), mine);
  }
  return drawn;
}

// One name per realm, at its strongest place in view. On the whole world the
// holdings layer names the realms instead.
export function nameBases(context, symbols, space, realms) {
  const anchors = new Map();
  for (const symbol of symbols) {
    const { lead } = look(symbol.group), held = anchors.get(lead.owner);
    if (lead.tier > 2 || lead.tier !== lead.base.tier) continue;
    if (!held || better(lead, look(held.group).lead)) anchors.set(lead.owner, symbol);
  }
  for (const [owner, { group, x, y, box }] of anchors) {
    const { lead } = look(group), name = realms.get(owner) ?? (group.side === OWN ? 'Your realm' : '');
    if (!name) continue;
    const size = lead.tier === 0 ? 15 : 12;
    context.font = `${lead.tier === 0 ? 'bold ' : ''}${size}px Georgia,serif`;
    const half = context.measureText(name).width / 2 + 3, deep = size / 2 + 3;
    const rectAt = at => [x - half, at - deep, x + half, at + deep];
    const at = [y + box.below + CLEAR + deep, y - box.above - CLEAR - deep].find(at => space.free(...rectAt(at)));
    if (at === undefined) continue;
    space.take(...rectAt(at), -4, 'town-name');
    space.namedRealms.add(owner);
    context.textAlign = 'center'; context.textBaseline = 'middle'; context.lineJoin = 'round';
    context.lineWidth = 3.5; context.strokeStyle = 'rgba(20,12,6,.85)'; context.strokeText(name, x, at);
    context.fillStyle = lead.tier === 0 ? '#fff6dc' : '#f2ead6'; context.fillText(name, x, at);
  }
}

// The outline of a mixed symbol, split among its owners by the weight they hold.
function shareRing(context, owners, width, trace) {
  const total = owners.reduce((sum, share) => sum + share.weight, 0);
  let from = -Math.PI / 2;
  context.lineWidth = width;
  for (const share of owners) {
    const to = from + share.weight / total * Math.PI * 2;
    context.strokeStyle = actorColour(share.colour);
    context.beginPath(); trace(from, to); context.stroke();
    from = to;
  }
}

// Small plaques count the buildings a symbol stands for, at every zoom: those
// folded into a building close up, and those of a whole town further out.
// Armies are never folded in: each one is its own symbol.
export function drawChips(context, placed, scale) {
  const u = 1 / scale;
  for (const p of placed) {
    if (p.buildings > 1) plaque(context, p.x, p.top + p.h + 6 * u, countText(p.buildings), p.owned, u);
  }
}

// `u` is the size of a CSS px in the units of the context.
const PLAQUE = 11;
function plaque(context, middle, y, text, owned, u = 1) {
  context.font = `bold ${Math.round(11 * u)}px 'Linux Libertine', serif`;
  context.textBaseline = 'middle'; context.textAlign = 'left';
  const cell = 18 * u, total = cell + 2 * u + context.measureText(text).width + 8 * u;
  const x = middle - total / 2 + 4 * u, cx = x + cell / 2;
  context.beginPath(); context.roundRect(middle - total / 2, y - 10 * u, total, 20 * u, 8 * u);
  context.fillStyle = owned ? '#1b140ccc' : '#1b140c99'; context.fill();
  context.fillStyle = '#d8c594'; context.beginPath(); context.moveTo(cx - 5 * u, y); context.lineTo(cx, y - 5 * u); context.lineTo(cx + 5 * u, y); context.lineTo(cx + 4 * u, y + 5 * u); context.lineTo(cx - 4 * u, y + 5 * u); context.closePath(); context.fill();
  context.fillStyle = '#fff6d8'; context.fillText(text, x + cell + 2 * u, y + .5 * u);
}
