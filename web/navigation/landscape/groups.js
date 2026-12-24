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
// A crowd costs a few numbers per cell; the cell itself, with its unit kinds,
// is made when somebody looks at it.
export function countCells(records) {
  const men = Math.floor(records.length / 5);
  // An open hash of cells, at most half full, and the men of a cell as a chain.
  const mask = 2 ** Math.ceil(Math.log2(Math.max(8, men * 2))) - 1, slots = new Int32Array(mask + 1);
  const next = new Int32Array(men + 1), head = [], xs = [], ys = [], counts = [], blows = [];
  for (let man = 1; man <= men; man++) {
    const at = (man - 1) * 5, tag = records[at], x = records[at + 1], y = records[at + 2], owner = records[at + 3];
    if (tag & 1) continue;
    const cx = Math.floor(x / UNIT_CELL), cy = Math.floor(y / UNIT_CELL);
    if (!(cx >= 0 && cx < STRIDE && cy >= 0 && cy < STRIDE)) continue;
    let slot = (Math.imul(cx, 73856093) ^ Math.imul(cy, 19349663) ^ Math.imul(owner * 2 + (tag >> 1 & 1), 83492791)) >>> 7 & mask;
    for (; slots[slot]; slot = slot + 1 & mask) {
      const held = (head[slots[slot] - 1] - 1) * 5;
      if (records[held + 3] === owner && ((records[held] ^ tag) & 2) === 0
        && Math.floor(records[held + 1] / UNIT_CELL) === cx && Math.floor(records[held + 2] / UNIT_CELL) === cy) break;
    }
    let cell = slots[slot] - 1;
    if (cell < 0) {
      cell = head.length; slots[slot] = cell + 1;
      head.push(0); xs.push(0); ys.push(0); counts.push(0); blows.push(0);
    }
    next[man] = head[cell]; head[cell] = man;
    xs[cell] += x; ys[cell] += y; counts[cell]++;
    if (tag & BLOWS) blows[cell]++;
  }
  const at = cell => (head[cell] - 1) * 5;
  return {
    size: head.length,
    worker: cell => !!(records[at(cell)] & 2),
    x: cell => xs[cell] / counts[cell], y: cell => ys[cell] / counts[cell], fighting: cell => blows[cell] > 0,
    open(cell, sideOf) {
      const from = at(cell), owner = records[from + 3], count = counts[cell], share = newShare(owner, records[from + 4]);
      for (let man = head[cell]; man; man = next[man]) tally(share, (records[(man - 1) * 5] >> 4 & 0xffff) - 1);
      return { worker: !!(records[from] & 2), side: sideOf(owner, !!(records[from] & 8)), owner, x: xs[cell] / count, y: ys[cell] / count,
        count, fighting: blows[cell], shares: [share], weight: count };
    },
  };
}

const everywhere = () => true;
// The cells for which `wanted(x, y, cell)` holds, of the workers or the soldiers.
function* openCells(cells, sideOf, worker, wanted) {
  for (let cell = 0; cell < cells.size; cell++) {
    if (cells.worker(cell) === worker && wanted(cells.x(cell), cells.y(cell), cell)) yield cells.open(cell, sideOf);
  }
}
export function countUnits(records, sideOf = (owner, own) => own ? OWN : FOE) {
  const cells = countCells(records);
  return Array.from({ length: cells.size }, (_, cell) => cells.open(cell, sideOf));
}

// The coarse world report of foreign men the detailed stream does not reach:
// [x, y, owner, colour, unit kind, men, civilian] per map cell.
export function readForces(values, sideOf) {
  const cells = [];
  for (let at = 0; at + 6 < values.length; at += 7) {
    const owner = values[at + 2], count = values[at + 5];
    cells.push({ worker: !!values[at + 6], side: sideOf(owner, false), owner, x: values[at], y: values[at + 1], count, fighting: 0, weight: count,
      shares: [{ ...newShare(owner, values[at + 3]), kind: values[at + 4], count, dominantCount: count }] });
  }
  return cells;
}

export function initUnits(stanceOf = () => 0) {
  const sideOf = (owner, own) => own ? OWN : stanceOf(owner) === 0 ? FOE : OTHER;
  const none = countCells([]);
  // `far` are rows as sent, `beyond` what they say; read again only when they or a stance changed.
  let revision, stamp = -Infinity, version = 0, cells = none, far = [], beyond = null, afar = [];
  const both = (worker, wanted) => [...openCells(cells, sideOf, worker, wanted),
    ...afar.filter(cell => cell.worker === worker && wanted(cell.x, cell.y))];
  return {
    get version() { return version; },
    ready: (next, now) => next !== revision && now - stamp >= CADENCE_MS,
    // The next update counts again, for instance when a stance changed.
    restage() { revision = undefined; beyond = null; },
    update(records, next, now) {
      cells = countCells(records); afar = beyond ??= readForces(far, sideOf);
      revision = next; stamp = now; version++;
    },
    // Men beyond the detailed stream; the next update counts them in. The rows
    // are a view of WASM memory that expires on return, so keep a copy.
    forces(values) { far = Array.from(values); beyond = null; revision = undefined; },
    // Those `wanted(x, y)`, for instance around the view.
    soldiers: (wanted = everywhere) => both(false, wanted),
    workers: (wanted = everywhere) => both(true, wanted),
    // Soldiers within `near` tiles of one who trades blows, and some beyond.
    brawlers(near) {
      const places = new Set(), key = (x, y) => Math.floor(x / near) * 100003 + Math.floor(y / near);
      for (let cell = 0; cell < cells.size; cell++) {
        if (!cells.fighting(cell) || cells.worker(cell)) continue;
        const x = cells.x(cell), y = cells.y(cell);
        for (let dx = -near; dx <= near; dx += near) for (let dy = -near; dy <= near; dy += near) places.add(key(x + dx, y + dy));
      }
      return places.size ? both(false, (x, y) => places.has(key(x, y))) : [];
    },
    reset() { revision = undefined; stamp = -Infinity; cells = none; far = []; beyond = null; afar = []; version++; },
  };
}

// Enemies that left sight, where they were last seen.
export const lastSeen = contacts => contacts.map(({ world: [x, y], kind }) => ({ x, y, side: SEEN, weight: 1, count: 1,
  fighting: 0, shares: [{ ...newShare(-1, 0xf09880), kind, count: 1, dominantCount: 1 }] }));
