import { buildingKinds, nativeEntry } from '/interface/menu/catalog.js';
import { actorColour } from '/minimap.js';
import { buildingSprite } from '/navigation/landscape/sprites.js';
import { declutter, grow } from '/navigation/landscape/layout/declutter.js';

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

// Merge overlapping places across realms. Reserve the largest tier while
// grouping, then size the final symbol for the winning owner's best site.
export function mergePlaces(bases, markers, project, width, height, scale) {
  const items = [];
  bases.forEach((base, id) => {
    const [x, y] = project([base.x, base.y]);
    if (!(x >= 0 && y >= 0 && x < width && y < height)) return;
    const tier = markers ? base.markerTier : base.tier;
    items.push({ x: x * scale, y: y * scale, lane: 0, id, base, tier, landmark: tier !== base.tier,
      shares: new Map([[base.owner, { owner: base.owner, colour: base.colour, weight: base.size, base, tier, id }]]),
      places: 1, weight: base.size, owned: base.owned });
  });
  const radius = item => grow(WIDTH[item.tier] / 2, item.places);
  const merge = (host, item) => {
    const weight = host.weight + item.weight;
    host.x = (host.x * host.weight + item.x * item.weight) / weight;
    host.y = (host.y * host.weight + item.y * item.weight) / weight;
    host.weight = weight; host.places += item.places; host.owned ||= item.owned;
    for (const [owner, share] of item.shares) {
      const held = host.shares.get(owner);
      // Keep each owner's best destination until the final weights are known.
      if (!held) host.shares.set(owner, share);
      else {
        const best = share.tier < held.tier || (share.tier === held.tier && share.base.size > held.base.size) ? share : held;
        host.shares.set(owner, { ...best, weight: held.weight + share.weight });
      }
    }
    host.tier = Math.min(host.tier, item.tier);
  };
  const places = declutter(items, radius, merge, true);
  for (const place of places) {
    // A village dot cannot displace a town or fortified site. Among
    // eligible owners the heaviest supplies the icon, name and destination.
    const owners = [...place.shares.values()].sort((a, b) => b.weight - a.weight || a.owner - b.owner);
    const lead = owners.find(share => share.tier < 3) ?? owners[0];
    const { base, tier, id } = lead;
    Object.assign(place, { base, tier, id, landmark: tier !== base.tier });
    place.r = radius(place);
    place.lead = lead; place.owners = owners.length > 1 ? owners : null;
  }
  return places.sort((a, b) => b.tier - a.tier || a.id - b.id);
}

// Draws the merged places and reserves their screen rectangles for the layers
// above. Returns what it drew.
export function drawBases(context, bases, continent, project, width, height, scale, space, realms, portraitFor, markers) {
  const u = 1 / scale, drawn = [];
  const visible = mergePlaces(bases, markers, project, width, height, scale);
  // Sites carry no town names. Choose one anchor per realm before painting
  // smaller symbols first, so a city cannot take its capital's name.
  const anchors = new Map();
  for (const place of visible) {
    if (continent || place.landmark || place.tier > 2) continue;
    const owner = place.lead.owner, held = anchors.get(owner);
    if (!held || place.tier < held.tier || (place.tier === held.tier && place.lead.weight > held.lead.weight)) {
      anchors.set(owner, place);
    }
  }
  for (const place of visible) {
    const { id, base, tier, landmark, places } = place;
    const r = place.r, sw = r * 2, colour = actorColour(place.lead.colour);
    const { kind, native } = nativeOf(base, landmark ? 0 : tier) ?? { kind: HOUSE, native: -1 };
    const sprite = tier === 3 ? null : buildingSprite(native, base.colour);
    const ratio = sprite ? sw / sprite.width : 0;
    const half = Math.max(r + 2, places > 1 ? 6 + String(places).length * 4 : 0,
      sprite ? Math.max(sprite.ox, sprite.width - sprite.ox) * ratio : 0);
    const above = tier === 3 ? r : Math.max(sw * .63, sprite ? sprite.oy * ratio : 0);
    const below = Math.max((tier === 3 ? r : r / 2) + (places > 1 ? 13 : 2),
      sprite ? (sprite.height - sprite.oy) * ratio : 0);
    const point = space.place(place.x, place.y, half, above, below, id, 'building');
    if (!point) continue;
    const [px, py] = point, x = px * u, y = py * u;
    if (tier === 3) {
      context.beginPath(); context.arc(x, y, r * .64 * u, 0, Math.PI * 2);
      context.fillStyle = colour; context.fill();
      context.lineWidth = 1.2 * u; context.strokeStyle = '#1b130a'; context.stroke();
      if (place.owners) shareRing(context, place.owners, 2.6 * u, (a, b) => context.arc(x, y, r * .64 * u, a, b));
      if (places > 1) badge(context, x, y + r * u, String(places), u);
      drawn.push({ id, base, x, y, w: sw * u, h: sw * u, kind: HOUSE, native: -1, sprite: false, sx: px, sy: py, r: place.r, places });
      continue;
    }
    const mine = !!place.owned, w = sw * u, rx = w / 2, ry = w / 4;
    if (tier === 0) {
      const glow = context.createRadialGradient(x, y, 4 * u, x, y, w * .75);
      glow.addColorStop(0, `${GLOW}.7)`); glow.addColorStop(1, `${GLOW}0)`);
      context.fillStyle = glow; context.beginPath(); context.ellipse(x, y, w * .75, w * .42, 0, 0, Math.PI * 2); context.fill();
    }
    context.globalAlpha = .58; context.fillStyle = colour;
    context.beginPath(); context.ellipse(x, y, rx, ry, 0, 0, Math.PI * 2); context.fill(); context.globalAlpha = 1;
    context.lineWidth = (mine ? 2.5 : 1.5) * u; context.strokeStyle = mine ? '#fff2a8' : '#1b130a'; context.stroke();
    if (place.owners) shareRing(context, place.owners, 3.2 * u, (a, b) => context.ellipse(x, y, rx, ry, 0, a, b));
    if (sprite) {
      const s = w / sprite.width;
      context.drawImage(sprite.canvas, x - sprite.ox * s, y - sprite.oy * s, w, sprite.height * s);
    } else {
      const icon = portraitFor(kind);
      if (icon) context.drawImage(icon, x - w * .35, y - w * .62, w * .7, w * .7);
    }
    if (places > 1) badge(context, x, y + ry + 4 * u, String(places), u);
    // Continent labels are placed once per realm on the holdings layer.
    const name = anchors.get(place.lead.owner) === place ? realms.get(place.lead.owner) ?? (base.owned ? 'Your realm' : '') : '';
    const label = tier === 0 ? { size: 15, bold: 'bold ', colour: '#fff6dc' } : { size: 12, bold: '', colour: '#f2ead6' };
    if (name) {
      context.font = `${label.bold}${label.size * u}px Georgia,serif`;
      const half = context.measureText(name).width / 2 / u, ly = py + below + label.size / 2 + 11;
      const text = [px - half - 3, ly - label.size / 2 - 3, px + half + 3, ly + label.size / 2 + 3];
      if (text[0] >= 0 && text[2] <= width * scale && text[3] <= height * scale && space.free(...text)) {
        space.take(...text, id, 'town-name');
        space.namedRealms.add(place.lead.owner);
        context.textAlign = 'center'; context.textBaseline = 'middle'; context.lineJoin = 'round';
        context.lineWidth = 3.5 * u; context.strokeStyle = 'rgba(20,12,6,.85)'; context.strokeText(name, x, ly * u);
        context.fillStyle = label.colour; context.fillText(name, x, ly * u);
      }
    }
    // The reserved symbol extends farther above its anchor than below it.
    const hitY = (py + (below - above) / 2) * u, h = (above + below) * u;
    drawn.push({ id, base, x, y: hitY, w, h, kind, native, sprite: !!sprite, sx: px, sy: py, r: place.r, places });
  }
  return drawn;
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

// A count plate for a merged symbol: how many places it holds.
function badge(context, x, y, text, u) {
  context.font = `bold ${11 * u}px Georgia,serif`;
  context.textAlign = 'center'; context.textBaseline = 'middle';
  const w = context.measureText(text).width + 8 * u, h = 14 * u;
  context.beginPath(); context.roundRect(x - w / 2, y - h / 2, w, h, 3 * u);
  context.fillStyle = 'rgba(22,16,9,.92)'; context.fill();
  context.lineWidth = u; context.strokeStyle = '#d8c594'; context.stroke();
  context.fillStyle = '#fff6d8'; context.fillText(text, x, y + .5 * u);
}

// Small plaques count the buildings folded into each place. Armies are never
// folded in: each one is its own symbol.
export function drawChips(context, placed, scale) {
  const u = 1 / scale;
  context.font = `bold ${Math.round(11 * u)}px 'Linux Libertine', serif`;
  context.textBaseline = 'middle'; context.textAlign = 'left';
  for (const p of placed) {
    if (p.buildings <= 1) continue;
    const cell = 18 * u;
    const text = String(p.buildings);
    const total = cell + 2 * u + context.measureText(text).width + 8 * u;
    let x = p.x - total / 2;
    const y = p.top + p.h + 6 * u;
    context.beginPath(); context.roundRect(x, y - 10 * u, total, 20 * u, 8 * u);
    context.fillStyle = p.owned ? '#1b140ccc' : '#1b140c99'; context.fill();
    x += 4 * u;
    const cx = x + cell / 2;
    context.fillStyle = '#d8c594'; context.beginPath(); context.moveTo(cx - 5 * u, y); context.lineTo(cx, y - 5 * u); context.lineTo(cx + 5 * u, y); context.lineTo(cx + 4 * u, y + 5 * u); context.lineTo(cx - 4 * u, y + 5 * u); context.closePath(); context.fill();
    context.fillStyle = '#fff6d8'; context.fillText(text, x + cell + 2 * u, y + .5 * u);
  }
}
