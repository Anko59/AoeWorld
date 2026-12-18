// The actor stream is sampled at HUD cadence. Camera animation reprojects the
// previous army centroids between samples.
const CADENCE_MS = 250;
// Stable world groups feed contact detection and the screen-space grouping pass.
export const ARMY_CELL = 24;     // tiles per grouping cell
export const ARMY_MIN_CELL = 6;  // units that make a cell count
export const ARMY_DOT = ARMY_MIN_CELL;
const BLOCK = 4;                 // cells per block side: 96 tiles
const STRIDE = 4096;
const KNEE_CROWD = 112 / 48;     // crowd at which the merge reach is 112 px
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
  if (!group.kinds) tally(host, group.kind, group.count);
  else for (const [kind, n] of group.kinds) tally(host, kind, n);
}

export function emptyGroup() {
  return { kinds: null, count: 0, dominantCount: 0, kind: -1, fighting: 0 };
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
      cell = { type, cx, cy, owner, key, colour: records[at + 4], friendly: false, count: 0, sea: 0, fighting: 0,
        x: 0, y: 0, kind: -1, dominantCount: 0, kinds: null, parent: null };
      cells.set(id, cell);
    }
    const kind = ((tag >> 4) & 0xffff) - 1;
    tally(cell, kind);
    cell.x += x; cell.y += y;
    if (tag & 4) cell.sea++;
    if (tag & 8) cell.friendly = true;
    if (tag & BLOWS) cell.fighting++;
  }
  const live = [];
  for (const cell of cells.values()) {
    if (!cell.type && cell.count >= ARMY_MIN_CELL) { live.push(cell); continue; }
    const { owner, colour, friendly, count, kind, fighting } = cell;
    (cell.type ? workers : scouts).push({ owner, colour, friendly, count, kind, fighting, kinds: cell.kinds, sea: cell.sea, dot: true,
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

// Merge around the largest host of each theatre. Fixed anchors keep the
// neighbourhood search bounded even on a long front of touching groups.
function theatres(groups, project, radius) {
  if (!radius) return groups;
  const bins = new Map(), result = [];
  for (const group of groups) {
    const [x, y] = project(group.world);
    const cx = Math.floor(x / radius), cy = Math.floor(y / radius);
    // Keep the search order and the full projected coordinates. Tiny
    // radii can produce very large indices, so avoid a fixed grid stride.
    const lane = group.owner * 8 + (group.type & 2 ? group.type : 0);
    let columns = bins.get(lane);
    if (!columns) { columns = new Map(); bins.set(lane, columns); }
    let host;
    for (let dx = -1; dx <= 1 && !host; dx++) {
      const column = columns.get(cx + dx);
      if (!column) continue;
      for (let dy = -1; dy <= 1 && !host; dy++) {
        const bucket = column.get(cy + dy);
        if (!bucket) continue;
        for (const h of bucket) {
          if (Math.hypot(x - h.anchor[0], y - h.anchor[1]) < radius) { host = h; break; }
        }
      }
    }
    if (!host) {
      host = { owner: group.owner, colour: group.colour, friendly: group.friendly,
        type: group.type, dot: group.dot, kinds: null, count: 0, dominantCount: 0, kind: -1, fighting: 0,
        sea: 0, world: [0, 0], anchor: [x, y] };
      result.push(host);
      let column = columns.get(cx);
      if (!column) { column = new Map(); columns.set(cx, column); }
      let bucket = column.get(cy);
      if (!bucket) { bucket = []; column.set(cy, bucket); }
      bucket.push(host);
    }
    combine(host, group);
    host.world[0] += group.world[0] * group.count; host.world[1] += group.world[1] * group.count;
    host.sea += group.sea;
  }
  for (const host of result) {
    host.world[0] /= host.count; host.world[1] /= host.count;
    if (host.type & 2) continue;
    host.type = host.sea * 2 > host.count ? 4 : 0;
    host.dot = host.count < ARMY_DOT;
  }
  return result.sort((a, b) => b.count - a.count);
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
    // Camera motion only translates anchors. Reuse the merge while the
    // visible membership and projection scale stay the same.
    visible(project, width, height, zoom, cx, cy, scale, armies, economy) {
      if (!nearby || nearby.zoom !== zoom || nearby.width !== width || nearby.height !== height
        || (Math.abs(cx - nearby.cx) + Math.abs(cy - nearby.cy)) * 64 * zoom > 128) {
        const inRange = group => {
          const [x, y] = project(group.world);
          return x >= -128 && x < width + 128 && y >= -128 && y < height + 128;
        };
        nearby = { zoom, width, height, cx, cy, groups: groups.filter(inRange),
          scouts: scouts.filter(inRange), workers: workers.filter(inRange) };
      }
      const visible = [];
      const collect = list => {
        for (const group of list) {
          const [x, y] = project(group.world);
          if (x >= 0 && x < width && y >= 0 && y < height) visible.push(group);
        }
      };
      if (armies) { collect(nearby.groups); collect(nearby.scouts); }
      if (economy) collect(nearby.workers);
      // Allow one independent marker per 160 x 160 CSS pixels, then widen
      // the merge reach with the crowd: linearly to 112 px, then with its
      // square root without a ceiling, so a fuller board folds into fewer,
      // larger symbols instead of piling them up.
      const budget = Math.max(12, width * height * scale * scale / (160 * 160));
      const crowd = Math.max(0, visible.length / budget - 1);
      const radius = (crowd <= KNEE_CROWD ? crowd * 48 : 112 * Math.sqrt(crowd / KNEE_CROWD)) / scale;
      if (merged && merged.zoom === zoom && merged.radius === radius
        && visible.length === merged.visible.length && visible.every((g, i) => g === merged.visible[i])) {
        return merged.hosts;
      }
      const hosts = theatres(visible, project, radius);
      merged = { visible, hosts, zoom, radius };
      return hosts;
    },
    reset() { nearby = merged = revision = undefined; stamp = -Infinity; groups = []; contacts = []; scouts = []; workers = []; },
  };
}
