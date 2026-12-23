// Resources as items of the shared grouping rule: every living node on explored
// ground is counted by kind in cells of the map, whatever the camera shows, so a
// forest or fishing ground stands for the same amount at every zoom.
import { grow } from '/navigation/landscape/layout/declutter.js';
import { REACH } from '/navigation/landscape/layout/group.js';
import { countText } from '/navigation/landscape/fights.js';
import { plate } from '/navigation/landscape/units.js';
import { resourceSprite } from '/interface/ui-art.js';

const KINDS = 5, WOOD = 1, FISH = 4, ART = ['food', 'wood', 'gold', 'stone'];
// Nodes are counted in cells of 8 tiles; wide views group cells of 32.
const FINE = 8, COARSE = 32, FOG = 256, SPAN = 4096;
// Nodes are cut down all the time; the counts follow at this pace.
const CADENCE_MS = 1000;
const FIRST_RETRY_MS = 2000, MAX_RETRY_MS = 30000;

export const resourceRule = {
  open: item => ({ count: item.count }),
  join(group, other) { group.count += other.count; },
};

const radius = group => Math.min(24, grow(10, group.count ** .6));
export function resourceBox(group) {
  const r = radius(group);
  return { half: Math.max(r, countText(group.count).length * 3.6 + 6), above: r, below: r + 13 };
}

const fish = new Path2D('M-9 0Q-2-8 5-2L10-6V6L5 2Q-2 8-9 0Z'), disc = new Path2D('M8 0A8 8 0 1 1-8 0A8 8 0 1 1 8 0Z');
export const resourceArt = group => group.side === FISH ? null : resourceSprite(ART[group.side]);
export function drawResource(context, { group, x, y }) {
  const r = radius(group), art = resourceArt(group);
  if (art) context.drawImage(art, x - r, y - r, r * 2, r * 2);
  else {
    context.save(); context.translate(x, y); context.scale(r / 10, r / 10);
    context.lineJoin = 'round'; context.strokeStyle = '#18252a'; context.lineWidth = 3;
    context.fillStyle = ['#e85b8a', '#b7d389', '#f2cf50', '#c4c8d0', '#a0def6'][group.side];
    const shape = group.side === FISH ? fish : disc;
    context.stroke(shape); context.fill(shape); context.restore();
  }
  plate(context, x, y + r + 5, countText(group.count), 10, '#6d6a55', true);
}

// A node by its tile, and whether the match placed it (bit 37 of its id) or the
// map holds it. Ids arrive as two halves.
const PLACED = 32, TILES = 1 << 18;
const tileKey = (x, y, placed) => (y * TILES + x) * 2 + (placed ? 1 : 0);
const idKey = (low, high) => tileKey(low >>> 1 & TILES - 1, (high & 31) * 8192 + (low >>> 19), high & PLACED);
const standKey = key => tileKey(Math.floor((key / 2) % TILES / FINE), Math.floor(key / 2 / TILES / FINE), false);

export function initResources(fog, changed = () => {}) {
  // Known nodes by tile, and trees of the map by stand: a cell with a count.
  // Those under unexplored ground wait in their fog pixel.
  const nodes = new Map(), stands = new Map(), waiting = new Map(), spent = new Set();
  const chart = initChart(changed);
  let listed = null, charted = false, living = 0;
  let cells = [new Map(), new Map()], width = 1, height = 1, fogged = -1, version = 0, stamp = -Infinity, dirty = false;
  function count({ kind, x, y }, n) {
    [FINE, COARSE].forEach((side, level) => {
      const key = (Math.floor(y / side) * SPAN + Math.floor(x / side)) * KINDS + kind;
      const cell = cells[level].get(key), total = (cell?.count ?? 0) + n;
      if (total <= 0) cells[level].delete(key);
      else if (!cell) cells[level].set(key, { x, y, side: kind, count: n, weight: n });
      else {
        // A cut node leaves the centre where it was.
        if (n > 0) { cell.x += (x - cell.x) * n / total; cell.y += (y - cell.y) * n / total; }
        cell.count = cell.weight = total;
      }
    });
    dirty = true;
  }
  const pixel = ({ x, y }) => Math.floor(y / height * FOG) * FOG + Math.floor(x / width * FOG);
  const explored = at => fog.disabled || fog.explored((at % FOG + .5) / FOG, (Math.floor(at / FOG) + .5) / FOG);
  function show(node) {
    const at = pixel(node);
    if (explored(at)) { node.shown = true; if (node.count) count(node, node.count); return; }
    (waiting.get(at) ?? waiting.set(at, new Set()).get(at)).add(node);
  }
  function reveal() {
    if (fogged === fog.revision) return;
    fogged = fog.revision;
    for (const [at, hidden] of waiting) if (explored(at)) { waiting.delete(at); hidden.forEach(show); }
  }
  // One node more or less stands at a tile.
  function change(key, n) {
    const node = nodes.get(key) ?? (key % 2 ? null : stands.get(standKey(key)));
    if (!node || node.count + n < 0) return;
    node.count += n; living += n;
    if (node.shown) count(node, n);
  }
  function recount() {
    cells = [new Map(), new Map()]; waiting.clear(); fogged = -1; dirty = true;
    living = 0;
    for (const known of [nodes, stands]) for (const node of known.values()) { living += node.count; node.shown = false; show(node); }
  }
  // The chart knows every node of the map; only placed nodes still come from the stream.
  function apply(rows) {
    charted = true;
    for (const key of nodes.keys()) if (key % 2 === 0) nodes.delete(key);
    for (let at = 0; at + 1 < rows.length; at += 2) {
      const kind = rows[at] & 7, amount = rows[at] >>> 3 & 127, x = rows[at] >>> 10, y = rows[at + 1];
      const key = tileKey(x, y, false), node = { kind, x: x + .5, y: y + .5, count: amount, shown: false };
      if (kind === WOOD) stands.set(standKey(key), node); else nodes.set(key, node);
    }
    for (const key of spent) if (key % 2 === 0) change(key, -1);
    recount();
  }
  return {
    get version() { return version; },
    // Living nodes, explored or not.
    get size() { return living; },
    // Wide views read the coarse cells: they are finer than a quarter of the reach.
    items: unit => [...cells[REACH.resource / 4 / unit >= COARSE ? 1 : 0].values()],
    map: chart.map,
    world(w, h) {
      if (w === width && h === height) return;
      width = w; height = h; recount();
    },
    // True when the counts moved since the last time it said so.
    refresh(now) {
      if (!charted) chart.load(apply);
      reveal();
      if (!dirty || now - stamp < CADENCE_MS) return false;
      dirty = false; stamp = now; version++;
      return true;
    },
    // Rows of five: kind, x, y and the node id as two halves.
    add(values) {
      if (typeof values?.length !== 'number') return;
      for (let at = 0; at + 4 < values.length; at += 5) {
        const kind = values[at], x = values[at + 1], y = values[at + 2], key = idKey(values[at + 3], values[at + 4]);
        if (![kind, x, y].every(Number.isFinite) || nodes.has(key) || (charted && key % 2 === 0)) continue;
        const node = { kind: Math.min(FISH, kind), x, y, count: spent.has(key) ? 0 : 1, shown: false };
        nodes.set(key, node); living += node.count; show(node);
      }
    },
    // Ids of nodes that are gone. A snapshot, from `begin` to `complete`, lists
    // them all, so what it leaves out stands again.
    remove(ids, begin, complete) {
      if (begin) listed = new Set();
      for (let at = 0; at + 1 < ids.length; at += 2) {
        const key = idKey(ids[at], ids[at + 1]);
        listed?.add(key);
        if (spent.has(key)) continue;
        spent.add(key); change(key, -1);
      }
      if (!complete || !listed) return;
      for (const key of spent) if (!listed.has(key)) { spent.delete(key); change(key, 1); }
      listed = null;
    },
    // The same map may follow, after a reconnect: its chart is asked for again.
    reset() { nodes.clear(); stands.clear(); spent.clear(); listed = null; charted = false; chart.map(); recount(); version++; },
  };
}

// Fetches the resource chart of the map once; a map still being prepared is
// asked again later.
function initChart(changed) {
  let hash = '', pending = false, delay = FIRST_RETRY_MS;
  return {
    map(next = hash) { hash = next; pending = false; delay = FIRST_RETRY_MS; },
    async load(apply) {
      if (!hash || pending) return;
      pending = true;
      const asked = hash;
      const response = await fetch(`/maps/${asked}/resources`).catch(() => null);
      const bytes = response?.ok ? await response.arrayBuffer().catch(() => null) : null;
      if (hash !== asked) return;
      if (bytes && bytes.byteLength % 8 === 0) { apply(new Uint32Array(bytes)); changed(); return; }
      if (response && response.status !== 503) return;
      setTimeout(() => { if (hash === asked) { pending = false; changed(); } }, delay);
      delay = Math.min(delay * 2, MAX_RETRY_MS);
    },
  };
}
