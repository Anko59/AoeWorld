// Resources as items of the shared grouping rule: every living node on explored
// ground is counted by kind in cells of the map, whatever the camera shows, so a
// forest or fishing ground stands for the same amount at every zoom.
import { grow } from '/navigation/landscape/layout/declutter.js';
import { REACH } from '/navigation/landscape/layout/group.js';
import { countText } from '/navigation/landscape/fights.js';
import { createCells } from '/navigation/landscape/resources/cells.js';
import { createStock } from '/navigation/landscape/resources/stock.js';
import { plate } from '/navigation/landscape/units.js';
import { resourceSprite } from '/interface/ui-art.js';
import { mapRequest } from '/interface/spectate/request.js';

const FISH = 4, ART = ['food', 'wood', 'gold', 'stone'];
// Nodes are counted in cells of 8 tiles; wide views group cells of 32.
const FINE = 8, COARSE = 32, FOG = 256;
// Nodes are cut down all the time; the counts follow at this pace.
const CADENCE_MS = 1000;
// Changes are worked off in steps of this many nodes: one step at once, so that
// what usually comes shows in the same frame, then more for a few ms each frame.
const FIRST_STEP = 4096, STEP = 1024, FRAME_MS = 4;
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

// The row of the chart a node of the map belongs to, or -1.
const rowOf = (stock, key) => key % 2 ? -1 : stock.find(Math.floor(key / 2) % TILES, Math.floor(key / 2 / TILES));

// Jobs in order, each a generator that yields after every node it touches
// or 16 fog pixels it looks at.
function initWork(done) {
  let jobs = [], frame = 0;
  function step(limit) {
    for (let n = 0; jobs.length && n < limit; n++) if (jobs[0].job.next().done) jobs.shift();
  }
  function later() {
    if (jobs.length) frame ||= requestAnimationFrame(run);
  }
  function run() {
    frame = 0;
    const end = performance.now() + FRAME_MS;
    do step(STEP); while (jobs.length && performance.now() < end);
    if (jobs.length) later(); else done();
  }
  return {
    get size() { return jobs.length; },
    add(job, batch) {
      jobs.push({ job, batch });
      // A hidden page gets no frames: each change works off a part of what waits.
      if (jobs.length === 1 || document.hidden) step(FIRST_STEP);
      later();
    },
    // Chart, discovery and visibility work have no depletion batch.
    discard(batch) { jobs = jobs.filter(item => item.batch !== batch); },
    supersede(batch) { jobs = jobs.filter(item => !item.batch || item.batch === batch); },
    clear() { jobs = []; },
  };
}

export function initResources(fog, changed = () => {}) {
  // Nodes the match told of, by tile, and all that the map's chart lists. A match
  // places a few thousand; until the chart is here the known natural ones count too.
  const nodes = new Map(), spent = new Set(), incoming = new Set(), empty = createStock(new Uint32Array(), FINE, FOG * FOG);
  let stock = empty;
  // Counted nodes by cell, and those under unexplored ground by their fog pixel;
  // the stock keeps its own list of those.
  const blank = (room = 0) => ({ cells: [createCells(FINE, room), createCells(COARSE, room >> 3)], waiting: new Map(), living: 0 });
  const chart = initChart(changed), work = initWork(() => { if (dirty) changed(); });
  let batch = {}, snapshot = null, charted = false, book = blank(), width = 1, height = 1, version = 0, stamp = -Infinity, dirty = false;
  // The world and fog switch the book was counted for, and the fog it knows.
  let counted = '', fogged = -1, recounting = false, revealing = false;
  function count(into, kind, x, y, n) {
    for (const cells of into.cells) cells.add(kind, x, y, n);
    dirty ||= into === book;
  }
  const pixel = (x, y) => Math.floor(y / height * FOG) * FOG + Math.floor(x / width * FOG);
  const explored = at => fog.disabled || fog.explored((at % FOG + .5) / FOG, (Math.floor(at / FOG) + .5) / FOG);
  const setting = () => [width, height, !!fog.disabled].join();
  function show(into, node) {
    const at = pixel(node.x, node.y);
    node.shown = explored(at);
    if (!node.shown) (into.waiting.get(at) ?? into.waiting.set(at, []).get(at)).push(node);
    else if (node.count) count(into, node.kind, node.x, node.y, node.count);
  }
  function showRow(into, row) {
    const x = stock.x(row), y = stock.y(row), at = pixel(x, y), shown = explored(at), living = stock.count(row);
    stock.show(row, shown);
    if (!shown) stock.hide(row, at);
    else if (living) count(into, stock.kind(row), x, y, living);
  }
  function* reveal() {
    fogged = fog.revision;
    let looked = 0;
    for (const [at, hidden] of book.waiting) {
      if (++looked % 16 === 0) yield;
      if (!explored(at)) continue;
      book.waiting.delete(at);
      for (const node of hidden) { show(book, node); yield; }
    }
    for (let at = 0; at < FOG * FOG; at++) {
      if (!stock.hidden(at)) continue;
      if (++looked % 16 === 0) yield;
      if (!explored(at)) continue;
      for (let row = stock.release(at), next; row >= 0; row = next) { next = stock.after(row); showRow(book, row); yield; }
    }
    revealing = false;
  }
  // One node more or less stands at a tile.
  function change(key, n) {
    const node = nodes.get(key);
    if (node) {
      if (node.count + n < 0) return;
      node.count += n; book.living += n;
      if (node.shown) count(book, node.kind, node.x, node.y, n);
      return;
    }
    const row = rowOf(stock, key);
    if (row < 0 || stock.count(row) + n < 0) return;
    stock.change(row, n); book.living += n;
    if (stock.shown(row)) count(book, stock.kind(row), stock.x(row), stock.y(row), n);
  }
  // Counts every node again; the book in use stays until the new one is whole.
  function* recount() {
    // Only a fully visible map needs room for every stand up front.
    const next = blank(fog.disabled ? nodes.size + stock.size : 0);
    counted = setting();
    const seen = fog.revision;
    for (const node of nodes.values()) { next.living += node.count; show(next, node); yield; }
    stock.forget();
    for (let row = 0; row < stock.size; row++) { next.living += stock.count(row); showRow(next, row); yield; }
    book = next; fogged = seen; dirty = true; recounting = false;
  }
  // The chart knows every node of the map; only placed nodes still come from the stream.
  function* apply(rows) {
    charted = true;
    for (const key of nodes.keys()) { if (key % 2 === 0) nodes.delete(key); yield; }
    const next = createStock(rows, FINE, FOG * FOG);
    yield* next.index();
    // Nothing of these nodes is counted yet, so only they change here.
    for (const key of spent) {
      const row = rowOf(next, key);
      if (row >= 0 && next.count(row)) next.change(row, -1);
      yield;
    }
    stock = next;
    yield* recount();
  }
  // The HUD sends all resident nodes again, even if the last frame has not
  // finished counting them. Keep one discovery per tile and source across
  // all pending batches. The borrowed view expires as soon as add returns.
  function add(values) {
    const fresh = [];
    for (let at = 0; at + 4 < values?.length; at += 5) {
      const high = values[at + 4];
      if (charted && !(high & PLACED)) continue;
      const key = idKey(values[at + 3], high);
      if (nodes.has(key) || incoming.has(key)) continue;
      const kind = values[at], x = values[at + 1], y = values[at + 2];
      if (!Number.isFinite(kind) || !Number.isFinite(x) || !Number.isFinite(y)) continue;
      incoming.add(key);
      fresh.push(key, kind, x, y);
    }
    if (fresh.length) work.add(discover(fresh));
  }
  function* discover(fresh) {
    for (let at = 0; at < fresh.length; at += 4, yield) {
      const key = fresh[at];
      incoming.delete(key);
      // The chart can have taken over since this batch arrived.
      if (charted && key % 2 === 0) continue;
      const node = { kind: Math.min(FISH, fresh[at + 1]), x: fresh[at + 2], y: fresh[at + 3],
        count: spent.has(key) ? 0 : 1, shown: false };
      nodes.set(key, node); book.living += node.count; show(book, node);
    }
  }
  function cut(key) {
    if (!spent.has(key)) { spent.add(key); change(key, -1); }
  }
  // Between replacements a cut is idempotent. One job consumes each
  // pending tile once, including additions made while the job yielded.
  function* drain(batch) {
    for (const key of batch.cuts) {
      batch.cuts.delete(key);
      cut(key);
      yield;
    }
    batch.cuts = null;
  }
  function* remove(ids, snapshot, complete) {
    // Earlier pages can still be abandoned. Publish their cuts only
    // when the final page has arrived, just like the amount cache.
    const { listed } = snapshot;
    if (complete) for (const key of listed) { cut(key); yield; }
    for (let at = 0; at + 1 < ids.length; at += 2, yield) {
      const key = idKey(ids[at], ids[at + 1]);
      listed.add(key);
      if (complete) cut(key);
    }
    if (!complete) return;
    for (const key of spent) { if (!listed.has(key)) { spent.delete(key); change(key, 1); } yield; }
  }
  function visit(unit, near, add) {
    book.cells[REACH.resource / 4 / unit >= COARSE ? 1 : 0].visit(near, add);
  }
  return {
    get pendingJobs() { return work.size; },
    get version() { return version; },
    get hiddenBytes() { return stock.hiddenBytes; },
    get charted() { return charted; },
    // Living nodes, explored or not.
    get size() { return book.living; },
    // Wide views read the coarse cells: they are finer than a quarter of the reach.
    visit,
    items(unit, near = () => true) {
      const found = [];
      visit(unit, near, item => found.push({ ...item }));
      return found;
    },
    map: chart.map,
    world(w, h) { width = w; height = h; },
    // True when the counts moved since the last time it said so.
    refresh(now) {
      if (!charted) chart.load(rows => work.add(apply(rows)));
      if (counted !== setting()) {
        if (!recounting) { recounting = true; work.add(recount()); }
      } else if (fogged !== fog.revision && !revealing) { revealing = true; work.add(reveal()); }
      if (!dirty || now - stamp < CADENCE_MS) return false;
      dirty = false; stamp = now; version++;
      return true;
    },
    // Rows of five: kind, x, y and the node id as two halves.
    add,
    // Ids of nodes that are gone. A snapshot, from `begin` to `complete`, lists
    // them all, so what it leaves out stands again.
    remove(ids, begin, complete, delta) {
      // As in the Rust cache, a new first page or standalone delta
      // abandons an unfinished snapshot. Keep the last complete one.
      if (snapshot && (begin || delta)) { work.discard(snapshot); snapshot = null; }
      if (begin) snapshot = { listed: new Set() };
      if (snapshot) {
        if (complete) work.supersede(snapshot);
        if (ids.length || complete) work.add(remove(new Uint32Array(ids), snapshot, complete), snapshot);
        if (complete) { snapshot = null; batch = {}; }
        return;
      }
      if (!ids.length) return;
      const start = !batch.cuts;
      const cuts = batch.cuts ??= new Set();
      for (let at = 0; at + 1 < ids.length; at += 2) cuts.add(idKey(ids[at], ids[at + 1]));
      if (start) work.add(drain(batch), batch);
    },
    // The same map may follow, after a reconnect: its chart is asked for again.
    reset() {
      work.clear(); incoming.clear(); nodes.clear(); stock = empty; spent.clear(); batch = {}; snapshot = null; charted = false; chart.map();
      book = blank(); counted = ''; recounting = revealing = false; version++;
    },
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
      const response = await fetch(`/maps/${asked}/resources`, mapRequest()).catch(() => null);
      const bytes = response?.ok ? await response.arrayBuffer().catch(() => null) : null;
      if (hash !== asked) return;
      if (bytes && bytes.byteLength % 8 === 0) { apply(new Uint32Array(bytes)); return; }
      if (response && response.status !== 503) return;
      setTimeout(() => { if (hash === asked) { pending = false; changed(); } }, delay);
      delay = Math.min(delay * 2, MAX_RETRY_MS);
    },
  };
}
