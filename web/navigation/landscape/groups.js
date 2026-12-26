// Soldiers and workers as items of the shared grouping rule. The actor stream
// is sampled at HUD cadence.
import { createCopy } from '/navigation/landscape/layout/copy.js';
import { FOE, OTHER, OWN, SEEN } from '/navigation/landscape/layout/group.js';

const CADENCE_MS = 250;
// Tiles on a side of the cells the stream is counted in, once per update.
export const UNIT_CELL = 8;
const STRIDE = 4096;
// Actor tag bit (set by the client): the unit is trading blows with an enemy.
export const BLOWS = 1 << 20;

// A single-kind group already represents its complete histogram. Only
// take a map (`spare`, or a new one) if a different kind joins, at any level.
export function tally(group, kind, count = 1, spare = null) {
  if (!group.kinds) {
    if (!group.count || group.kind === kind) {
      group.kind = kind;
      group.count += count;
      group.dominantCount = group.count;
      return;
    }
    spare?.clear();
    group.kinds = (spare ?? new Map()).set(group.kind, group.count);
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
    shares: item.shares.map(({ owner, colour, count, kind, dominantCount, kinds }) =>
      ({ owner, colour, count, kind, dominantCount, kinds: kinds && new Map(kinds) })) }),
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

// Counts actor streams (tag, x, y, owner, colour) into cells of one owner.
// Trade, fishing and villagers (tag & 2) are workers and never join an army.
// A crowd costs a few numbers per cell; the cell itself, with its unit kinds,
// is made when somebody looks at it. A late game counts megabytes of men
// several times a second: every count uses the same memory, so the cells are
// those of the last one. They keep nothing of the stream.
export function createCells() {
  // An open hash of cells, at most half full, and the men of a cell as a chain.
  let slots = new Int32Array(0), next = slots, tags = slots, room = 0, size = 0;
  let head, place, side, counts, blows, xs, ys, colours;
  function widen(cells) {
    const wider = (Type, old) => { const values = new Type(cells); if (old && size) values.set(old.subarray(0, size)); return values; };
    [head, place, side, counts, blows] = [head, place, side, counts, blows].map(old => wider(Int32Array, old));
    [xs, ys, colours] = [xs, ys, colours].map(old => wider(Float64Array, old));
    room = cells;
  }
  return {
    count(records) {
      const men = Math.floor(records.length / 5), mask = 2 ** Math.ceil(Math.log2(Math.max(8, men * 2))) - 1;
      size = 0;
      // Some room to grow, and the space given back when a crowd leaves.
      if (men >= next.length || men * 4 < next.length) {
        const most = men + (men >> 2) + 1;
        next = new Int32Array(most); tags = new Int32Array(most);
        widen(64);
      }
      if (mask >= slots.length || (mask + 1) * 4 < slots.length) slots = new Int32Array(mask + 1); else slots.fill(0, 0, mask + 1);
      for (let man = 1; man <= men; man++) {
        const at = (man - 1) * 5, tag = records[at], x = records[at + 1], y = records[at + 2];
        if (tag & 1) continue;
        const cx = Math.floor(x / UNIT_CELL), cy = Math.floor(y / UNIT_CELL);
        if (!(cx >= 0 && cx < STRIDE && cy >= 0 && cy < STRIDE)) continue;
        const ground = cx * STRIDE + cy, whose = records[at + 3] * 2 + (tag >> 1 & 1);
        let slot = (Math.imul(cx, 73856093) ^ Math.imul(cy, 19349663) ^ Math.imul(whose, 83492791)) >>> 7 & mask;
        while (slots[slot] && (place[slots[slot] - 1] !== ground || side[slots[slot] - 1] !== whose)) slot = slot + 1 & mask;
        let cell = slots[slot] - 1;
        if (cell < 0) {
          if (size === room) widen(room * 2);
          cell = size++; slots[slot] = size;
          place[cell] = ground; side[cell] = whose; head[cell] = xs[cell] = ys[cell] = counts[cell] = blows[cell] = 0;
        }
        tags[man] = tag; next[man] = head[cell]; head[cell] = man;
        // A cell takes its colour from its last man, as its side below.
        colours[cell] = records[at + 4];
        xs[cell] += x; ys[cell] += y; counts[cell]++;
        if (tag & BLOWS) blows[cell]++;
      }
    },
    get size() { return size; },
    worker: cell => !!(side[cell] & 1),
    x: cell => xs[cell] / counts[cell], y: cell => ys[cell] / counts[cell], fighting: cell => blows[cell] > 0,
    // Writes the cell into `item`, one that newItem() made.
    open(cell, sideOf, item) {
      const owner = side[cell] >> 1, count = counts[cell], [share] = item.shares;
      share.owner = owner; share.colour = colours[cell]; share.count = share.dominantCount = 0; share.kind = -1; share.kinds = null;
      for (let man = head[cell]; man; man = next[man]) tally(share, (tags[man] >> 4 & 0xffff) - 1, 1, item.map);
      item.map = share.kinds;
      item.worker = !!(side[cell] & 1); item.side = sideOf(owner, !!(tags[head[cell]] & 8)); item.owner = owner;
      item.x = xs[cell] / count; item.y = ys[cell] / count;
      item.count = item.weight = count; item.fighting = blows[cell];
      return item;
    },
  };
}
const newItem = () => ({ worker: false, side: 0, owner: 0, x: 0, y: 0, count: 0, fighting: 0, weight: 0, shares: [newShare(0, 0)], map: null });

const everywhere = () => true;
export function countUnits(records, sideOf = (owner, own) => own ? OWN : FOE) {
  const cells = createCells();
  cells.count(records);
  return Array.from({ length: cells.size }, (_, cell) => cells.open(cell, sideOf, newItem()));
}

// The coarse world report of foreign men the detailed stream does not reach:
// [x, y, owner, colour, unit kind, men, civilian] per map cell.
// An item can have held a mixed or fighting group of nearby men last time.
function openForce(values, at, sideOf, item) {
  const owner = values[at + 2], count = values[at + 5], [share] = item.shares;
  item.worker = !!values[at + 6]; item.side = sideOf(owner, false); item.owner = owner;
  item.x = values[at]; item.y = values[at + 1]; item.count = item.weight = count;
  item.fighting = 0; share.kinds = item.map = null;
  share.owner = owner; share.colour = values[at + 3]; share.kind = values[at + 4]; share.count = share.dominantCount = count;
  return item;
}

export function initUnits(stanceOf = () => 0) {
  const sideOf = (owner, own) => own ? OWN : stanceOf(owner) === 0 ? FOE : OTHER;
  const cells = createCells(), opened = [], afar = createCopy(), reports = createCopy();
  // Hold reports until their matching detailed count. Both stay packed,
  // even when zooming out makes the whole world part of the view.
  let revision, stamp = -Infinity, version = 0, read = true, peak = 0;
  // The workers or the soldiers for which `wanted(x, y, cell)` holds. The items
  // are used again by the next call: who keeps one copies it, as unitRule does.
  function both(worker, wanted) {
    const found = [];
    for (let cell = 0; cell < cells.size; cell++) {
      if (cells.worker(cell) !== worker || !wanted(cells.x(cell), cells.y(cell), cell)) continue;
      found.push(cells.open(cell, sideOf, opened[found.length] ??= newItem()));
    }
    const values = afar.values;
    for (let at = 0; at + 6 < values.length; at += 7) {
      if (!!values[at + 6] !== worker || !wanted(values[at], values[at + 1])) continue;
      found.push(openForce(values, at, sideOf, opened[found.length] ??= newItem()));
    }
    peak = Math.max(peak, found.length);
    return found;
  }
  function release() {
    revision = undefined; stamp = -Infinity; cells.count([]); afar.take([]);
    opened.length = peak = 0; read = false;
  }
  return {
    get version() { return version; },
    ready: (next, now) => next !== revision && now - stamp >= CADENCE_MS,
    // The next update counts again, for instance when a stance changed.
    restage() { revision = undefined; },
    update(records, next, now) {
      // Share the scratch items between fights, armies and workers, but
      // release the extra ones after the camera leaves a crowd.
      if (peak * 4 < opened.length) opened.length = peak;
      peak = 0;
      cells.count(records);
      if (!read) { afar.take(reports.values); read = true; }
      revision = next; stamp = now; version++;
    },
    // Men beyond the detailed stream; the next update counts them in. The rows
    // are a view of WASM memory that expires on return, so keep a copy.
    forces(values) { if (reports.take(values)) { read = false; revision = undefined; } },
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
    release,
    reset() { release(); reports.take([]); read = true; version++; },
  };
}

// Enemies that left sight, where they were last seen.
export const lastSeen = contacts => contacts.map(({ world: [x, y], kind }) => ({ x, y, side: SEEN, weight: 1, count: 1,
  fighting: 0, shares: [{ ...newShare(-1, 0xf09880), kind, count: 1, dominantCount: 1 }] }));
