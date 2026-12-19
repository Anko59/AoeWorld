import { buildingKind, buildingKinds, names, nativeEntry } from '/interface/menu/catalog.js';
import { actorColour } from '/minimap.js';
import { buildingSprite } from '/navigation/landscape/sprites.js';
import { drawBases, drawChips, groupBases } from '/navigation/landscape/bases.js';

// Minimum on-screen width (CSS px) per building kind; true size takes over when zoomed in.
const MIN = { 0: 84, 16: 88, 17: 56, 18: 56, 19: 56, 1: 30, 2: 34, 3: 34, 4: 40, 8: 28, 14: 30 };
const RANK = { 0: 9, 16: 8, 17: 6, 18: 5, 19: 5, 6: 4, 13: 4, 10: 4, 11: 4, 9: 4, 12: 3, 8: 3, 14: 3, 4: 2, 2: 2, 3: 2, 1: 1 };

// Batch footprints in world tiles so a regional redraw only submits the
// geometry that can intersect the camera. The symbol layer folds overlaps.
const STRIDE = 10, GROUP_TILES = 128;
const rankOf = row => (RANK[row[5]] ?? 1) * 2 + row[7];

function groupSites(values) {
  const groups = [], columns = new Map();
  for (let at = 0; at + STRIDE <= values.length; at += STRIDE) {
    let end = at;
    while (end < at + STRIDE && Number.isFinite(values[end])) end++;
    if (end !== at + STRIDE) continue;
    const x0 = values[at + 1], y0 = values[at + 2], x1 = values[at + 3], y1 = values[at + 4];
    const kind = values[at + 5], owned = values[at + 7];
    if ((owned !== 0 && owned !== 1)
      || !(buildingKinds[kind] || nativeEntry(1, kind)) || x1 <= x0 || y1 <= y0) continue;
    const x = Math.floor(x0 / GROUP_TILES), y = Math.floor(y0 / GROUP_TILES);
    let column = columns.get(x);
    if (!column) { column = new Map(); columns.set(x, column); }
    let group = column.get(y);
    if (!group) {
      group = { bounds: [x0, y0, x1, y1], pending: [], plots: new Map(), walls: new Map(), farms: null, furrows: null,
        fields: 0, borders: 0, symbols: [] };
      column.set(y, group);
      groups.push(group); // Keep first-seen order for equal-ranked symbols.
    }
    const box = group.bounds;
    box[0] = Math.min(box[0], x0); box[1] = Math.min(box[1], y0);
    box[2] = Math.max(box[2], x1); box[3] = Math.max(box[3], y1);
    group.pending.push(at);
  }
  return groups;
}

// Each group is built at most once, when a footprint or sprite can overlap
// the camera. Offscreen groups only need bounds and offsets into the snapshot.
function prepareGroup(group, values) {
  for (const at of group.pending) {
    const x0 = values[at + 1], y0 = values[at + 2], x1 = values[at + 3], y1 = values[at + 4];
    const kind = values[at + 5], colour = values[at + 6];
    if ([7, 15, 20, 21, 22, 23].includes(kind)) {
      // Walls, gates and crossing foundations belong to the road switch.
      const key = colour + values[at + 7] * 0x1000000;
      let path = group.walls.get(key);
      if (!path) { path = new Path2D(); group.walls.set(key, path); }
      path.rect(x0, y0, x1 - x0, y1 - y0);
      continue;
    }
    if (kind === 5) {
      group.fields++;
      group.farms ??= new Path2D();
      group.furrows ??= new Path2D();
      group.farms.rect(x0, y0, x1 - x0, y1 - y0);
      for (let n = 1; n < 4; n++) {
        const x = x0 + (x1 - x0) * n / 4;
        group.furrows.moveTo(x, y0); group.furrows.lineTo(x, y1);
      }
    } else {
      group.borders++;
      let path = group.plots.get(colour);
      if (!path) { path = new Path2D(); group.plots.set(colour, path); }
      path.rect(x0, y0, x1 - x0, y1 - y0);
      const row = values.subarray(at, at + STRIDE);
      const rank = rankOf(row);
      (group.symbols[rank] ??= []).push(row);
    }
  }
  group.pending = null;
}

function* visibleSymbols(groups) {
  for (let rank = RANK[0] * 2 + 1; rank >= 0; rank--) {
    for (const group of groups) {
      if (group.symbols[rank]) yield* group.symbols[rank];
    }
  }
}

export function initSettlements(portraitFor) {
  const layer = document.createElement('div');
  layer.id = 'strategic-settlements'; layer.hidden = true;
  document.body.append(layer);
  const nodes = new Map();
  let placed = [], hits = [], snapshot = new Float64Array(), groups = [], bases = null;
  let live = new Set();
  // Accessible label of every drawn place.
  function touch(id, kind, native, owned) {
    let node = nodes.get(id);
    if (!node) { node = document.createElement('span'); node.className = 'settlement-label'; nodes.set(id,node); layer.append(node); }
    const name = buildingKind(kind), flag = String(!!owned);
    if (node.dataset.kind !== name || node.dataset.owned !== flag) {
      node.dataset.owned = flag; node.dataset.kind = name; node.textContent = names[name];
      node.setAttribute('aria-label', `${owned ? 'Your ' : ''}${names[name]}`);
    }
    if (node.dataset.native !== String(native)) node.dataset.native = String(native);
    live.add(id);
  }
  let markerBases = null, homeCircles = null;
  const rank = tier => (a, b) => a[tier] - b[tier] || b.owned - a.owned || b.size - a.size;
  const rankedBases = () => bases ??= groupBases(snapshot).sort(rank('tier'));
  const prune = () => { for (const [id,node] of nodes) if (!live.has(id)) { node.remove(); nodes.delete(id); } };
  return {
    update(values) {
      if (values.length === snapshot.length) {
        let at = 0;
        while (at < values.length && snapshot[at] === values[at]) at++;
        if (at === values.length) return false;
      }
      // The input can alias WASM memory. Own the latest sites immediately,
      // but build paths and symbol rows only when the map draws them.
      snapshot = new Float64Array(values);
      groups = null; bases = null; markerBases = null; homeCircles = null;
      return true;
    },
    show(value) { layer.hidden = !value; },
    // The outer marker range and map zoom draw bases by tier instead of building symbols; see bases().
    draw(context, project, ownership, width, height, scale, plane, zoom, space, tiered = false, { buildings = true, roads = true } = {}) {
      groups ??= groupSites(snapshot);
      const visible = [];
      let fields = 0, borders = 0;
      const margin = Math.max(176 / scale, 256 * zoom);
      plane(); context.lineWidth = 1 / (64 * zoom);
      for (const group of groups) {
        const [x0, y0, x1, y1] = group.bounds;
        const [left] = project([x0, y1]), [right] = project([x1, y0]);
        const [, top] = project([x0, y0]), [, bottom] = project([x1, y1]);
        // Sprites can extend beyond their footprint, including just outside the view.
        if (left > width + margin || right < -margin || top > height + margin || bottom < -margin) continue;
        if (group.pending) prepareGroup(group, snapshot);
        visible.push(group);
        if (left <= width && right >= 0 && top <= height && bottom >= 0) {
          if (roads) for (const [key, path] of group.walls) {
            context.fillStyle = actorColour(key & 0xffffff);
            context.globalAlpha = key >= 0x1000000 ? .12 : .45;
            context.fill(path); context.globalAlpha = 1;
          }
          if (!buildings) continue;
          if (group.farms) fields += group.fields;
          if (group.farms && !tiered) {
            context.fillStyle = '#baa05a'; context.fill(group.farms);
            context.strokeStyle = '#6c5936'; context.stroke(group.farms);
            context.stroke(group.furrows);
          }
          // At settlement scale, only holdings tint the ground.
          if (ownership && !tiered) for (const [colour, path] of group.plots) {
            context.fillStyle = context.strokeStyle = actorColour(colour);
            context.globalAlpha = .14; context.fill(path); context.stroke(path); context.globalAlpha = 1;
          }
          if (ownership) borders += group.borders;
        }
      }
      context.setTransform(1, 0, 0, 1, 0, 0);
      // One strong symbol per place: highest rank first, each symbol reserves
      // its screen rectangle, and anything that would overlap folds into it as a count.
      placed = []; hits = []; live = new Set();
      let sprites = 0;
      if (!buildings) { prune(); return { fields, borders, icons: 0, sprites }; }
      if (tiered) return { fields, borders, icons: 0, sprites };
      for (const row of visibleSymbols(visible)) {
        // Avoid allocating a typed-array iterator for every house in a city.
        const x0 = row[1], y0 = row[2], x1 = row[3], y1 = row[4];
        const [x,y] = project([(x0+x1)/2,(y0+y1)/2]);
        const kind = row[5], colour = row[6], native = row[8];
        const sprite = buildingSprite(native, colour);
        const minimum = MIN[kind] ?? 46;
        const css = Math.max(minimum, sprite ? sprite.native * zoom : 0);
        const w = css / scale;
        const s = sprite ? w / sprite.width : 1;
        const left = sprite ? x - sprite.ox * s : x - w / 2, top = sprite ? y - sprite.oy * s : y - w * .75;
        const h = sprite ? sprite.height * s : w;
        if (left > width || left + w < 0 || top > height || top + h < 0) continue;
        // Include the sprite and the count chip drawn after grouping.
        const r = [Math.min(left * scale, x * scale - 36), top * scale,
          Math.max((left + w) * scale, x * scale + 36), (top + h) * scale + 17];
        const at = space.owner(...r);
        if (at !== undefined) {
          if (at >= 0) placed[at]?.fold(kind);
          continue;
        }
        const id = row[0], owned = row[7], owner = row[9];
        const index = placed.length;
        space.take(...r, index);
        placed.push({ id, x, y, w, h, left, top, kind, colour, owned, owner, buildings: 1, world: [(x0+x1)/2,(y0+y1)/2],
          fold() { this.buildings++; } });
        const tint = actorColour(colour), base = w * .42;
        context.fillStyle = '#0006'; context.beginPath(); context.ellipse(x, y + w * .04, base * 1.05, base * .52, 0, 0, Math.PI * 2); context.fill();
        context.beginPath(); context.ellipse(x, y, base, base * .5, 0, 0, Math.PI * 2);
        context.globalAlpha = owned ? .32 : .18; context.fillStyle = tint; context.fill(); context.globalAlpha = 1;
        context.lineWidth = owned ? 2 / scale : 1 / scale; context.strokeStyle = owned ? '#fff8d6' : '#2b2116'; context.stroke();
        if (sprite) { context.drawImage(sprite.canvas, left, top, w, h); sprites++; }
        else { const art = portraitFor(kind); if (art) context.drawImage(art, x - w * .4, y - w * .7, w * .8, w * .8); }
        touch(id, kind, native, owned);
        hits.push({ x: left + w / 2, y: top + h / 2, w, h, world: placed[index].world });
      }
      prune();
      return { fields, borders, icons: placed.length, sprites };
    },
    // Place large settlements first so a village never displaces a capital.
    bases(context, project, width, height, scale, space, realms, continent, markers) {
      rankedBases();
      if (markers) markerBases ??= bases.slice().sort(rank('markerTier'));
      const drawn = drawBases(context, markers ? markerBases : bases, continent, project, width, height,
        scale, space, realms, portraitFor, markers);
      let sprites = 0;
      for (const { id, base, x, y, w, h, kind, native, sprite } of drawn) {
        if (sprite) sprites++;
        touch(`base${id}`, kind, native, base.owned);
        hits.push({ x, y, w, h, world: [base.x, base.y] });
      }
      prune();
      return { icons: drawn.length, sprites,
        symbols: drawn.map(d => ({ layer: 'buildings', lane: 0, x: d.sx, y: d.sy, r: d.r, count: d.places })) };
    },
    // World circles around your own settlements: hostile groups inside them are raiders.
    homes() {
      rankedBases();
      return homeCircles ??= bases.filter(base => base.owned).map(base => ({ x: base.x, y: base.y, r: Math.max(24, Math.sqrt(base.size) * 3.5) }));
    },
    // Building counts of each place; armies are never folded into them.
    chips(context, scale) { drawChips(context, placed, scale); },
    pick(x,y) { return hits.find(p => Math.abs(x-p.x)<=p.w/2 && Math.abs(y-p.y)<=p.h/2)?.world ?? null; },
    reset() { groups = []; hits = []; placed = []; snapshot = new Float64Array(); layer.replaceChildren(); nodes.clear(); },
  };
}
