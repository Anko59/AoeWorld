// The actor stream is sampled at HUD cadence. Camera animation reprojects the
// previous army centroids between samples.
import { armyDiameter, heroSize, workerDiameter } from '/navigation/landscape/units.js';
import { declutter } from '/navigation/landscape/layout/declutter.js';
import { trainingKinds } from '/interface/menu/catalog.js';

// The kind code a General's actor record carries.
export const GENERAL_KIND = trainingKinds.indexOf('General');

const CADENCE_MS = 250;
const symbolDiameter = (eco, count) => eco ? workerDiameter(count) : armyDiameter(count);
// Stable world groups feed contact detection and the screen-space grouping pass.
export const ARMY_CELL = 24;     // tiles per grouping cell
export const ARMY_MIN_CELL = 6;  // units that make a cell count
export const ARMY_DOT = ARMY_MIN_CELL;
const BLOCK = 4;                 // cells per block side: 96 tiles
const STRIDE = 4096;
// Actor tag bit (set by the client): the unit is trading blows with an enemy.
export const BLOWS = 1 << 20;

// A single-kind group already represents its complete histogram. Only
// allocate a map if a different kind joins, at any grouping level.
export function tally(group, kind, count = 1) {
  if (!group.kinds) {
    if (!group.count || group.kind === kind) {
      group.kind = kind;
      group.count += count;
      group.dominantCount = group.count;
      return;
    }
    group.kinds = new Map([[group.kind, group.count]]);
  }
  const total = (group.kinds.get(kind) ?? 0) + count;
  group.kinds.set(kind, total);
  if (total > group.dominantCount || (total === group.dominantCount && kind < group.kind)) {
    group.kind = kind;
    group.dominantCount = total;
  }
  group.count += count;
}

function combine(host, group) {
  host.fighting += group.fighting;
  host.generals += group.generals ?? 0;
  if (!group.kinds) tally(host, group.kind, group.count);
  else for (const [kind, n] of group.kinds) tally(host, kind, n);
}

export function emptyGroup() {
  return { kinds: null, count: 0, dominantCount: 0, kind: -1, fighting: 0, generals: 0 };
}

// Connected world cells of one owner become one army. Villagers and trade
// (tag & 2) are not armies. One pass bins units into cells, one union-find
// joins touching cells inside the same 96 x 96 tile block.
export function groupArmies(records, scouts = [], workers = []) {
  const cells = new Map();
  for (let at = 0; at + 4 < records.length; at += 5) {
    const tag = records[at];
    if (tag & 1) continue;
    const x = records[at + 1], y = records[at + 2], owner = records[at + 3];
    const cx = Math.floor(x / ARMY_CELL), cy = Math.floor(y / ARMY_CELL);
    if (!(cx >= 0 && cx < STRIDE && cy >= 0 && cy < STRIDE)) continue;
    // Economic actors share the scan but never join or bridge an army.
    const type = tag & 2 ? tag & 6 : 0;
    const key = ((owner * STRIDE + cy) * STRIDE + cx);
    const id = type ? -1 - key * 8 - type : key;
    let cell = cells.get(id);
    if (!cell) {
      cell = { type, cx, cy, owner, key, colour: records[at + 4], friendly: false, count: 0, sea: 0, fighting: 0, generals: 0,
        x: 0, y: 0, kind: -1, dominantCount: 0, kinds: null, parent: null };
      cells.set(id, cell);
    }
    const kind = ((tag >> 4) & 0xffff) - 1;
    tally(cell, kind);
    cell.x += x; cell.y += y;
    if (tag & 4) cell.sea++;
    if (tag & 8) cell.friendly = true;
    if (tag & BLOWS) cell.fighting++;
    if (kind === GENERAL_KIND) cell.generals++;
  }
  const live = [];
  for (const cell of cells.values()) {
    if (!cell.type && cell.count >= ARMY_MIN_CELL) { live.push(cell); continue; }
    const { owner, colour, friendly, count, kind, fighting, generals } = cell;
    (cell.type ? workers : scouts).push({ owner, colour, friendly, count, kind, fighting, generals, kinds: cell.kinds, sea: cell.sea, dot: true,
      type: cell.type || (cell.sea * 2 > count ? 4 : 0), world: [cell.x / count, cell.y / count] });
  }
  const find = cell => {
    let root = cell;
    while (root.parent) root = root.parent;
    while (cell.parent) { const next = cell.parent; cell.parent = root; cell = next; }
    return root;
  };
  for (const cell of live) {
    for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
      const nx = cell.cx + dx, ny = cell.cy + dy;
      if ((!dx && !dy) || nx < 0 || ny < 0 || nx >= STRIDE || ny >= STRIDE) continue;
      if (Math.floor(nx / BLOCK) !== Math.floor(cell.cx / BLOCK)
        || Math.floor(ny / BLOCK) !== Math.floor(cell.cy / BLOCK)) continue;
      const other = cells.get((cell.owner * STRIDE + ny) * STRIDE + nx);
      if (!other || other.count < ARMY_MIN_CELL) continue;
      const a = find(cell), b = find(other);
      // The lower key stays the root so the result never depends on arrival order.
      if (a !== b) { if (a.key < b.key) b.parent = a; else a.parent = b; }
    }
  }
  const armies = new Map();
  for (const cell of live) {
    const root = find(cell);
    let army = armies.get(root);
    if (!army) {
      army = { ...emptyGroup(), owner: cell.owner, colour: cell.colour, friendly: false, sea: 0, world: [0, 0] };
      armies.set(root, army);
    }
    combine(army, cell);
    army.world[0] += cell.x; army.world[1] += cell.y;
    army.sea += cell.sea;
    army.friendly ||= cell.friendly;
  }
  return [...armies.values()].map(army => {
    army.world[0] /= army.count; army.world[1] /= army.count;
    army.type = army.sea * 2 > army.count ? 4 : 0;
    army.dot = army.count < ARMY_DOT;
    return army;
  }).sort((a, b) => b.count - a.count
    || a.world[0] - b.world[0] || a.world[1] - b.world[1] || a.owner - b.owner);
}

// Screen-space merge: any groups whose drawn symbols overlap, whatever their
// owner, become one host, repeated until none overlap (see declutter). Items
// are in CSS pixels; the radius is the symbol's drawn radius. A host of several
// owners is mixed: it keeps the biggest owner's colour and icon and lists every
// owner's share in `owners` for the split ring.
function theatres(groups, project, scale) {
  const items = groups.map(group => {
    const [x, y] = project(group.world);
    return { x: x * scale, y: y * scale, count: group.count, members: [group], lane: 0, eco: !!(group.type & 2) };
  });
  // A lone General's army is drawn as his medallion, whose size is its own.
  const radius = item => ((item.members.length === 1 && heroSize(item.members[0])) || symbolDiameter(item.eco, item.count)) / 2 + 2;
  const merge = (host, item) => {
    const total = host.count + item.count;
    host.x = (host.x * host.count + item.x * item.count) / total;
    host.y = (host.y * host.count + item.y * item.count) / total;
    host.count = total; host.eco &&= item.eco;
    for (const member of item.members) host.members.push(member);
  };
  return declutter(items, radius, merge, true).map(({ members, eco }) => {
    if (members.length === 1) return members[0];
    const shares = new Map();
    const host = { ...emptyGroup(), owner: -1, colour: 0, friendly: false, type: 0, sea: 0, world: [0, 0], dot: false, owners: null };
    for (const group of members) {
      let share = shares.get(group.owner);
      if (!share) { share = { ...emptyGroup(), owner: group.owner, colour: group.colour, friendly: false }; shares.set(group.owner, share); }
      combine(share, group);
      share.friendly ||= group.friendly;
      host.fighting += group.fighting;
      host.count += group.count;
      host.world[0] += group.world[0] * group.count; host.world[1] += group.world[1] * group.count;
      host.sea += group.sea;
    }
    const owners = [...shares.values()].sort((a, b) => b.count - a.count || a.owner - b.owner);
    const lead = owners[0];
    // The biggest owner names the symbol: its colour, owner and unit kinds.
    host.members = members;
    host.owner = lead.owner; host.colour = lead.colour; host.kinds = lead.kinds; host.kind = lead.kind;
    host.friendly = lead.friendly;
    host.dominantCount = lead.dominantCount; host.generals = lead.generals;
    if (owners.length > 1) host.owners = owners.map(({ owner, colour, count, friendly }) => ({ owner, colour, count, friendly }));
    host.world[0] /= host.count; host.world[1] /= host.count;
    host.type = eco ? members[0].type : host.sea * 2 > host.count ? 4 : 0;
    return host;
  }).sort((a, b) => b.count - a.count);
}

export function initUnitGroups() {
  let revision, stamp = -Infinity;
  let nearby, merged, contacts = [], groups = [], scouts = [], workers = [];
  return {
    ready(nextRevision, now) {
      return nextRevision !== revision && now - stamp >= CADENCE_MS;
    },
    update(records, nextRevision, now) {
      nearby = merged = undefined; scouts = []; workers = [];
      groups = groupArmies(records, scouts, workers);
      contacts = [...groups, ...scouts];
      revision = nextRevision; stamp = now;
    },
    groups: () => groups,
    // Armies and lone patrols alike: any of them can be in a fight.
    contacts: () => contacts,
    // Camera motion only translates symbols, so overlaps do not change: merge
    // the groups near the view once and reuse it until the projection scale or
    // the nearby membership changes.
    visible(project, width, height, zoom, cx, cy, scale, armies, economy) {
      if (!nearby || nearby.zoom !== zoom || nearby.width !== width || nearby.height !== height
        || (Math.abs(cx - nearby.cx) + Math.abs(cy - nearby.cy)) * 64 * zoom > 128) {
        const inRange = group => {
          const [x, y] = project(group.world);
          return x >= -128 && x < width + 128 && y >= -128 && y < height + 128;
        };
        nearby = { zoom, width, height, cx, cy, groups: groups.filter(inRange),
          scouts: scouts.filter(inRange), workers: workers.filter(inRange) };
        merged = undefined;
      }
      // Padding is only for the pan cache. Reuse a merge while the actual
      // visible membership stays identical, even across a small pan.
      const visible = [];
      const collect = list => {
        for (const group of list) {
          const [x, y] = project(group.world);
          if (x >= 0 && x < width && y >= 0 && y < height) visible.push(group);
        }
      };
      if (armies) { collect(nearby.groups); collect(nearby.scouts); }
      if (economy) collect(nearby.workers);
      if (!merged || merged.scale !== scale || merged.visible.length !== visible.length
        || visible.some((group, i) => merged.visible[i] !== group)) {
        merged = { scale, visible, hosts: theatres(visible, project, scale) };
      }
      return merged.hosts;
    },
    reset() { nearby = merged = revision = undefined; stamp = -Infinity; groups = []; contacts = []; scouts = []; workers = []; },
  };
}
