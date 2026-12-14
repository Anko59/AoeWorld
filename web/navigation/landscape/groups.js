// The actor stream is sampled at HUD cadence. Camera animation reprojects the
// previous army centroids between samples.
const CADENCE_MS = 250;
// Armies are grouped in world tiles, so zooming never regroups them.
export const ARMY_CELL = 24;     // tiles per grouping cell
export const ARMY_MIN_CELL = 6;  // units that make a cell count
export const ARMY_DOT = 100;     // under this many men an army is a dot
const BLOCK = 4;                 // cells per block side: 96 tiles
const STRIDE = 4096;

export function tally(group, kind, count = 1) {
  const total = (group.kinds.get(kind) ?? 0) + count;
  group.kinds.set(kind, total);
  if (total > group.dominantCount || (total === group.dominantCount && kind < group.kind)) {
    group.kind = kind;
    group.dominantCount = total;
  }
  group.count += count;
}

export function emptyGroup() {
  return { kinds: new Map(), count: 0, dominantCount: 0, kind: -1 };
}

// Connected world cells of one owner become one army. Villagers and trade
// (tag & 2) are not armies. One pass bins units into cells, one union-find
// joins touching cells inside the same 96 x 96 tile block.
export function groupArmies(records) {
  const cells = new Map();
  for (let at = 0; at + 4 < records.length; at += 5) {
    const tag = records[at];
    if (tag & 3) continue;
    const x = records[at + 1], y = records[at + 2], owner = records[at + 3];
    const cx = Math.floor(x / ARMY_CELL), cy = Math.floor(y / ARMY_CELL);
    if (!(cx >= 0 && cx < STRIDE && cy >= 0 && cy < STRIDE)) continue;
    const key = (owner * STRIDE + cy) * STRIDE + cx;
    let cell = cells.get(key);
    if (!cell) {
      cell = { cx, cy, owner, key, colour: records[at + 4], friendly: false, count: 0, sea: 0,
        x: 0, y: 0, kinds: new Map(), parent: null };
      cells.set(key, cell);
    }
    const kind = (tag >> 4) - 1;
    cell.kinds.set(kind, (cell.kinds.get(kind) ?? 0) + 1);
    cell.count++; cell.x += x; cell.y += y;
    if (tag & 4) cell.sea++;
    if (tag & 8) cell.friendly = true;
  }
  const live = [...cells.values()].filter(cell => cell.count >= ARMY_MIN_CELL);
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
    for (const [kind, count] of cell.kinds) tally(army, kind, count);
    army.world[0] += cell.x; army.world[1] += cell.y;
    army.sea += cell.sea;
    army.friendly ||= cell.friendly;
  }
  return [...armies.values()].map(army => {
    army.world[0] /= army.count; army.world[1] /= army.count;
    army.type = army.sea * 2 > army.count ? 4 : 0;
    army.dot = army.count < ARMY_DOT;
    return army;
  }).sort((a, b) => a.friendly - b.friendly || b.count - a.count
    || a.world[0] - b.world[0] || a.world[1] - b.world[1] || a.owner - b.owner);
}

export function initUnitGroups() {
  let revision, view, stamp = -Infinity;
  let groups = [];
  return {
    ready(nextRevision, nextView, now) {
      return (nextRevision !== revision || nextView !== view) && now - stamp >= CADENCE_MS;
    },
    update(records, nextRevision, nextView, now) {
      groups = groupArmies(records);
      revision = nextRevision; view = nextView; stamp = now;
    },
    groups: () => groups,
    reset() { revision = view = undefined; stamp = -Infinity; groups = []; },
  };
}
