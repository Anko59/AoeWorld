import { buildingKind, names } from '/interface/menu/catalog.js';
import { actorColour } from '/minimap.js';
import { buildingSprite } from '/navigation/landscape/sprites.js';
import { drawBases, drawChips } from '/navigation/landscape/bases.js';
import { createBases } from '/navigation/landscape/places/bases.js';
import { createPlots, prepare, symbolsOf } from '/navigation/landscape/places/plots.js';
import { eachChange, patchRows, sortedRows, storeRows } from '/navigation/landscape/places/rows.js';

// Minimum on-screen width (CSS px) per building kind; true size takes over when zoomed in.
const MIN = { 0: 84, 16: 88, 17: 56, 18: 56, 19: 56, 1: 30, 2: 34, 3: 34, 4: 40, 8: 28, 14: 30 };

export function initSettlements(portraitFor) {
  const layer = document.createElement('div');
  layer.id = 'strategic-settlements'; layer.hidden = true;
  document.body.append(layer);
  const nodes = new Map();
  let placed = [], hits = [], version = 0;
  // A single owned buffer, patched in place between snapshots.
  let snapshot = new Float64Array(), buffer = snapshot;
  let bases = createBases(), plots = createPlots();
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
  let homeCircles = null;
  const places = () => bases.list(snapshot);
  const prune = () => { for (const [id,node] of nodes) if (!live.has(id)) { node.remove(); nodes.delete(id); } };
  return {
    // `others` also hears of every building that is gone, new or different.
    update(values, others) {
      if (values.length === snapshot.length) {
        let at = 0;
        while (at < values.length && snapshot[at] === values[at]) at++;
        if (at === values.length) return false;
      }
      // The input can alias WASM memory. Own the latest sites immediately,
      // but build paths and symbol rows only when the map draws them.
      const rows = sortedRows(values), all = [bases, plots, ...others ? [others] : []];
      eachChange(snapshot, rows, (rows, at) => { for (const one of all) one.remove(rows, at); },
        (rows, at) => { for (const one of all) one.add(rows, at); });
      ({ buffer, rows: snapshot } = storeRows(buffer, rows));
      homeCircles = null; version++;
      return true;
    },
    // The rows that changed, in id order, and the ids of buildings that are gone.
    patch(rows, gone, others) {
      if (!rows.length && !gone.length) return false;
      const all = [bases, plots, ...others ? [others] : []];
      const next = patchRows({ buffer, rows: snapshot }, rows, gone, (rows, at) => { for (const one of all) one.remove(rows, at); },
        (rows, at) => { for (const one of all) one.add(rows, at); });
      buffer = next.buffer; snapshot = next.rows;
      homeCircles = null; version++;
      return true;
    },
    get version() { return version; },
    rows: () => snapshot,
    retained: () => plots.retained(),
    places,
    show(value) {
      layer.hidden = !value;
      if (!value) plots.release();
    },
    // The outer marker range and map zoom draw bases by tier instead of building symbols; see bases().
    draw(context, project, ownership, width, height, scale, plane, zoom, space, tiered = false, { buildings = true, roads = true } = {}) {
      const visible = [];
      let fields = 0, borders = 0;
      const margin = Math.max(176 / scale, 256 * zoom);
      plane(); context.lineWidth = 1 / (64 * zoom);
      for (const group of plots.squares(snapshot)) {
        const [x0, y0, x1, y1] = group.bounds;
        const [left] = project([x0, y1]), [right] = project([x1, y0]);
        const [, top] = project([x0, y0]), [, bottom] = project([x1, y1]);
        // Sprites can extend beyond their footprint, including just outside the view.
        const near = left <= width + margin && right >= -margin && top <= height + margin && bottom >= -margin;
        const inside = left <= width && right >= 0 && top <= height && bottom >= 0;
        prepare(group, snapshot, buildings && !tiered && near, roads && inside);
        const { detail } = group;
        if (detail) visible.push(group);
        if (inside) {
          if (group.walls) for (const [key, path] of group.walls) {
            context.fillStyle = actorColour(key & 0xffffff);
            context.globalAlpha = key >= 0x1000000 ? .12 : .45;
            context.fill(path); context.globalAlpha = 1;
          }
          if (!buildings) continue;
          fields += group.fields;
          if (detail?.farms) {
            context.fillStyle = '#baa05a'; context.fill(detail.farms);
            context.strokeStyle = '#6c5936'; context.stroke(detail.farms);
            context.stroke(detail.furrows);
          }
          // At settlement scale, only holdings tint the ground.
          if (ownership && detail) for (const [colour, path] of detail.plots) {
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
      if (!buildings) prune();
      if (!buildings || tiered) return { fields, borders, icons: 0, sprites };
      for (const row of symbolsOf(visible)) {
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
        if (at !== undefined) { placed[at]?.fold(kind); continue; }
        const id = row[0], owned = row[7], owner = row[9];
        const index = placed.length;
        space.take(...r, index);
        placed.push({ id, block: r, x, y, w, h, left, top, kind, colour, owned, owner, buildings: 1, world: [(x0+x1)/2,(y0+y1)/2],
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
      return { fields, borders, icons: placed.length, sprites, blocks: placed.map(({ block }) => block) };
    },
    // Draws the settlement symbols of the board; the context is in CSS px.
    bases(context, symbols, scale) {
      const drawn = drawBases(context, symbols, portraitFor);
      let sprites = 0;
      for (const { id, base, x, y, w, h, kind, native, sprite } of drawn) {
        if (sprite) sprites++;
        touch(`base${id}`, kind, native, base.owned);
        hits.push({ x: x / scale, y: y / scale, w: w / scale, h: h / scale, world: [base.x, base.y] });
      }
      prune();
      return { icons: drawn.length, sprites };
    },
    // World circles around your own settlements: hostile groups inside them are raiders.
    homes() {
      return homeCircles ??= places().filter(base => base.owned).map(base => ({ x: base.x, y: base.y, r: Math.max(24, Math.sqrt(base.size) * 3.5) }));
    },
    // Building counts of each place; armies are never folded into them.
    chips(context, scale) { drawChips(context, placed, scale); },
    pick(x,y) { return hits.find(p => Math.abs(x-p.x)<=p.w/2 && Math.abs(y-p.y)<=p.h/2)?.world ?? null; },
    reset() {
      hits = []; placed = []; bases = createBases(); plots = createPlots(); homeCircles = null; version++;
      snapshot = buffer = new Float64Array(); layer.replaceChildren(); nodes.clear(); live.clear();
    },
  };
}
