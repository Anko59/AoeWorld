// Soldiers and workers as items of the shared grouping rule. The actor stream
// is sampled at HUD cadence.
import { FOE, OTHER, OWN, SEEN } from '/navigation/landscape/layout/group.js';

const CADENCE_MS = 250;
// Tiles on a side of the cells the stream is counted in, once per update.
export const UNIT_CELL = 8;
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

const newShare = (owner, colour) => ({ owner, colour, count: 0, kind: -1, dominantCount: 0, kinds: null });

// How groups of men add up: one share per owner, each with its unit kinds.
export const unitRule = {
  open: item => ({ count: item.count, fighting: item.fighting,
    shares: item.shares.map(share => ({ ...share, kinds: share.kinds && new Map(share.kinds) })) }),
  join(group, other) {
    group.count += other.count; group.fighting += other.fighting;
    for (const share of other.shares) {
      let held = group.shares.find(s => s.owner === share.owner);
      if (!held) group.shares.push(held = newShare(share.owner, share.colour));
      if (!share.kinds) tally(held, share.kind, share.count);
      else for (const [kind, n] of share.kinds) tally(held, kind, n);
    }
  },
};
// The owner with the most men names the symbol: its colour and one unit icon.
export const leadShare = group => group.shares.reduce((a, b) =>
  b.count > a.count || (b.count === a.count && b.owner < a.owner) ? b : a);

// Counts an actor stream (tag, x, y, owner, colour) into cells of one owner.
// Trade, fishing and villagers (tag & 2) are workers and never join an army.
export function countUnits(records, sideOf = (owner, own) => own ? OWN : FOE) {
  const cells = new Map();
  for (let at = 0; at + 4 < records.length; at += 5) {
    const tag = records[at];
    if (tag & 1) continue;
    const x = records[at + 1], y = records[at + 2], owner = records[at + 3];
    const cx = Math.floor(x / UNIT_CELL), cy = Math.floor(y / UNIT_CELL);
    if (!(cx >= 0 && cx < STRIDE && cy >= 0 && cy < STRIDE)) continue;
    const key = ((owner * STRIDE + cy) * STRIDE + cx) * 2 + (tag >> 1 & 1);
    let cell = cells.get(key);
    if (!cell) {
      const share = newShare(owner, records[at + 4]);
      cell = { worker: !!(tag & 2), side: sideOf(owner, !!(tag & 8)), owner, x: 0, y: 0, count: 0, fighting: 0, shares: [share] };
      cells.set(key, cell);
    }
    tally(cell.shares[0], ((tag >> 4) & 0xffff) - 1);
    cell.count++; cell.x += x; cell.y += y;
    if (tag & BLOWS) cell.fighting++;
  }
  for (const cell of cells.values()) { cell.x /= cell.count; cell.y /= cell.count; cell.weight = cell.count; }
  return [...cells.values()];
}

// The coarse world report of foreign men the detailed stream does not reach:
// [x, y, owner, colour, unit kind, men, civilian] per map cell.
export function readForces(values, sideOf) {
  const cells = [];
  for (let at = 0; at + 6 < values.length; at += 7) {
    const [x, y, owner, colour, kind, count, civilian] = values.slice(at, at + 7);
    cells.push({ worker: !!civilian, side: sideOf(owner, false), owner, x, y, count, fighting: 0, weight: count,
      shares: [{ ...newShare(owner, colour), kind, count, dominantCount: count }] });
  }
  return cells;
}

export function initUnits(stanceOf = () => 0) {
  const sideOf = (owner, own) => own ? OWN : stanceOf(owner) === 0 ? FOE : OTHER;
  let revision, stamp = -Infinity, version = 0, soldiers = [], workers = [], far = [];
  return {
    get version() { return version; },
    ready: (next, now) => next !== revision && now - stamp >= CADENCE_MS,
    // The next update counts again, for instance when a stance changed.
    restage() { revision = undefined; },
    update(records, next, now) {
      const cells = countUnits(records, sideOf).concat(readForces(far, sideOf));
      soldiers = cells.filter(cell => !cell.worker); workers = cells.filter(cell => cell.worker);
      revision = next; stamp = now; version++;
    },
    // Men beyond the detailed stream; the next update counts them in. The rows
    // are a view of WASM memory that expires on return, so keep a copy.
    forces(values) { far = Array.from(values); revision = undefined; },
    soldiers: () => soldiers,
    workers: () => workers,
    reset() { revision = undefined; stamp = -Infinity; soldiers = []; workers = []; far = []; version++; },
  };
}

// Enemies that left sight, where they were last seen.
export const lastSeen = contacts => contacts.map(({ world: [x, y], kind }) => ({ x, y, side: SEEN, weight: 1, count: 1,
  fighting: 0, shares: [{ ...newShare(-1, 0xf09880), kind, count: 1, dominantCount: 1 }] }));
