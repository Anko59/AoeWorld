// Resources as items of the shared grouping rule: every known living node is
// counted by kind in cells of the map, whatever the camera shows, so a forest
// or fishing ground stands for the same amount at every zoom.
import { grow } from '/navigation/landscape/layout/declutter.js';
import { REACH } from '/navigation/landscape/layout/group.js';
import { countText } from '/navigation/landscape/fights.js';
import { plate } from '/navigation/landscape/units.js';
import { resourceSprite } from '/interface/ui-art.js';

const KINDS = 5, FISH = 4, ART = ['food', 'wood', 'gold', 'stone'];
// Nodes are counted in cells of 8 tiles; wide views group cells of 32.
const FINE = 8, COARSE = 32, FOG = 256, SPAN = 4096;
// Nodes are cut down all the time; the counts follow at this pace.
const CADENCE_MS = 1000;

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

export function initResources(fog) {
  // Known nodes by id; those under unexplored ground wait in their fog pixel.
  const nodes = new Map(), waiting = new Map(), spent = new Set();
  let cells = [new Map(), new Map()], width = 1, height = 1, fogged = -1, version = 0, stamp = -Infinity, dirty = false;
  function count({ kind, x, y }, n) {
    [FINE, COARSE].forEach((side, level) => {
      const key = (Math.floor(y / side) * SPAN + Math.floor(x / side)) * KINDS + kind;
      const cell = cells[level].get(key), total = (cell?.count ?? 0) + n;
      if (total <= 0) cells[level].delete(key);
      else if (!cell) cells[level].set(key, { x, y, side: kind, count: n, weight: n });
      else {
        // A cut node leaves the centre where it was.
        if (n > 0) { cell.x += (x - cell.x) / total; cell.y += (y - cell.y) / total; }
        cell.count = cell.weight = total;
      }
    });
    dirty = true;
  }
  const pixel = ({ x, y }) => Math.floor(y / height * FOG) * FOG + Math.floor(x / width * FOG);
  const explored = at => fog.disabled || fog.explored((at % FOG + .5) / FOG, (Math.floor(at / FOG) + .5) / FOG);
  function show(node) {
    const at = pixel(node);
    if (explored(at)) { node.shown = true; count(node, 1); return; }
    (waiting.get(at) ?? waiting.set(at, new Set()).get(at)).add(node);
  }
  function reveal() {
    if (fogged === fog.revision) return;
    fogged = fog.revision;
    for (const [at, hidden] of waiting) if (explored(at)) { waiting.delete(at); hidden.forEach(show); }
  }
  function clear() { cells = [new Map(), new Map()]; waiting.clear(); fogged = -1; dirty = true; }
  return {
    get version() { return version; },
    get size() { return nodes.size; },
    // Wide views read the coarse cells: they are finer than a quarter of the reach.
    items: unit => [...cells[REACH.resource / 4 / unit >= COARSE ? 1 : 0].values()],
    world(w, h) {
      if (w === width && h === height) return;
      width = w; height = h; clear();
      for (const node of nodes.values()) { node.shown = false; show(node); }
    },
    // True when the counts moved since the last time it said so.
    refresh(now) {
      reveal();
      if (!dirty || now - stamp < CADENCE_MS) return false;
      dirty = false; stamp = now; version++;
      return true;
    },
    // Rows of five: kind, x, y and the node id as two halves.
    add(values) {
      if (typeof values?.length !== 'number') return;
      for (let at = 0; at + 4 < values.length; at += 5) {
        const kind = values[at], x = values[at + 1], y = values[at + 2], key = `${values[at + 4]}:${values[at + 3]}`;
        if (![kind, x, y].every(Number.isFinite) || nodes.has(key) || spent.has(key)) continue;
        const node = { kind: Math.min(FISH, kind), x, y, shown: false };
        nodes.set(key, node); show(node);
      }
    },
    // Ids of nodes that are gone; `begin` starts the whole list again.
    remove(ids, begin) {
      if (begin) spent.clear();
      for (let at = 0; at + 1 < ids.length; at += 2) {
        const key = `${ids[at + 1]}:${ids[at]}`, node = nodes.get(key);
        spent.add(key);
        if (!node) continue;
        nodes.delete(key);
        if (node.shown) count(node, -1); else waiting.get(pixel(node))?.delete(node);
      }
    },
    reset() { nodes.clear(); spent.clear(); clear(); version++; },
  };
}
