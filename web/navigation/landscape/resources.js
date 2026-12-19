import { declutter, grow } from '/navigation/landscape/layout/declutter.js';

const CADENCE_MS = 250;
// Merge resource nodes within their kind before the shared placement pass.
const BASE = { forest: 12, fish: 16, deposit: 6 };
const LANES = { forest: 100, fish: 101, deposit: 200 };
const BIN = 8;

const fish = new Path2D('M-9 0Q-2-8 5-2L10-6V6L5 2Q-2 8-9 0Z');
const trees = new Path2D('M-11 5l4-8 4 8Zm7 0 5-13 5 13Zm8 0 4-9 4 9ZM0 5h2v3H0Z');
const COLOURS = ['#e85b8a', '#3c8f4a', '#f2cf50', '#c4c8d0'];

// Nodes within one 8 px bin are certain to overlap, so they start as one item.
function layout(nodes, kind, lane, project, scale, width, height, usable) {
  const bins = new Map();
  for (const node of nodes) {
    const [x, y] = project(node.world);
    if (!(x >= 0 && x < width && y >= 0 && y < height) || !usable(node)) continue;
    const px = x * scale, py = y * scale;
    const key = (Math.floor(px / BIN) * 65536 + Math.floor(py / BIN)) * 8 + (lane & 7);
    const bin = bins.get(key);
    if (bin) { bin.count++; bin.x += px; bin.y += py; bin.sumX += node.world[0]; bin.sumY += node.world[1]; continue; }
    bins.set(key, { x: px, y: py, count: 1, lane, kind, sumX: node.world[0], sumY: node.world[1], first: node.world });
  }
  const items = [...bins.values()].map(bin => ({ ...bin, x: bin.x / bin.count, y: bin.y / bin.count }));
  const merge = (host, item) => {
    const total = host.count + item.count;
    host.x = (host.x * host.count + item.x * item.count) / total;
    host.y = (host.y * host.count + item.y * item.count) / total;
    host.count = total; host.sumX += item.sumX; host.sumY += item.sumY;
  };
  return declutter(items, item => grow(BASE[kind === 'deposit' ? 'deposit' : kind], item.count), merge);
}

export function initResourceMarkers() {
  let raster = null, source, view, stamp = -Infinity;
  let symbols = [], rects = [];
  return {
    terrain(value) { raster = value; },
    rects: () => rects,
    ready(nextSource, nextView, now) {
      return nextSource !== source || (nextView !== view && now - stamp >= CADENCE_MS);
    },
    update(state, scale, project, fog, resources, nextSource, nextView, now) {
      const [worldWidth, worldHeight, , , width, height] = state;
      source = nextSource; view = nextView; stamp = now;
      const explored = ([x, y]) => fog.disabled || fog.explored(x / worldWidth, y / worldHeight);
      const terrainAt = ([x, y]) => {
        const { samples, cells } = raster;
        return cells[Math.floor(y / worldHeight * samples) * samples + Math.floor(x / worldWidth * samples)] & 15;
      };
      const wet = center => !raster || (terrainAt(center) >= 8 && terrainAt(center) <= 11 && explored(center));
      const run = (kind, filter, usable) => layout(resources.filter(filter), kind, LANES[kind], project, scale, width, height, usable);
      // A centre that lands off the water or the explored map keeps a member's spot.
      const place = (list, ok) => list.map(item => {
        const center = [item.sumX / item.count, item.sumY / item.count];
        return { ...item, world: ok(center) ? center : item.first };
      });
      symbols = [
        ...place(run('forest', node => node.kind === 1, node => explored(node.world)), explored)
          .map(s => ({ ...s, kind: 'forest' })),
        ...place(run('fish', node => node.kind >= 4, () => true), wet).map(s => ({ ...s, kind: 'fish' })),
        ...resources.filter(node => node.kind !== 1 && node.kind < 4)
          .reduce((all, node) => (all[node.kind] ??= []).push(node) && all, [])
          .flatMap((nodes, id) => nodes ? place(layout(nodes, 'deposit', LANES.deposit + id, project, scale, width, height, () => true),
            () => true).map(s => ({ ...s, kind: 'deposit', id })) : []),
      ];
    },
    // Draws one kind of symbol and returns how many it drew.
    draw(context, project, scale, width, height, kind) {
      let count = 0;
      const u = 1 / scale;
      for (const symbol of symbols) {
        if (symbol.kind !== kind) continue;
        let [x, y] = project(symbol.world);
        if (!(x >= 0 && x < width && y >= 0 && y < height)) continue;
        if (this.space) {
          const r = symbol.r, label = String(symbol.count);
          const half = kind === 'deposit' ? r : Math.max(r * 1.06, 5 + label.length * 4);
          const below = kind === 'deposit' || symbol.count === 1 ? r : Math.max(r, 8 * r / BASE[kind] + 16);
          const point = this.space.place(x * scale, y * scale, half, r, below, -6, kind);
          if (!point) continue;
          x = point[0] * u; y = point[1] * u;
        }
        context.save();
        context.translate(x, y);
        const s = symbol.r / BASE[kind] * u;
        context.scale(s, s);
        context.lineJoin = 'round';
        if (kind === 'deposit') {
          const side = BASE.deposit * 2 - 2;
          context.fillStyle = '#101910'; context.fillRect(-side / 2 - 1, -side / 2 - 1, side + 2, side + 2);
          context.fillStyle = COLOURS[symbol.id]; context.fillRect(-side / 2, -side / 2, side, side);
          if (symbol.count > 1) {
            context.font = "bold 9px 'Linux Libertine', serif"; context.textAlign = 'center'; context.textBaseline = 'middle';
            context.fillStyle = '#101910'; context.fillText(String(symbol.count), 0, .5, side);
          }
        } else {
          context.strokeStyle = '#18252a'; context.lineWidth = 3;
          context.fillStyle = kind === 'forest' ? '#b7d389' : '#a0def6';
          const shape = kind === 'forest' ? trees : fish;
          context.stroke(shape); context.fill(shape);
        }
        context.restore();
        // The count plate keeps one small size however big the group grows.
        if (kind !== 'deposit' && symbol.count > 1) {
          const label = String(symbol.count);
          context.save();
          context.translate(x, y + (8 * symbol.r / BASE[kind] + 8) * u); context.scale(u, u);
          context.font = "bold 11px 'Linux Libertine', serif";
          const badge = Math.max(18, context.measureText(label).width + 8);
          context.beginPath(); context.roundRect(-badge / 2, -7, badge, 14, 4);
          context.fillStyle = '#18252a'; context.fill();
          context.fillStyle = '#fff6d8'; context.textAlign = 'center'; context.textBaseline = 'middle';
          context.fillText(label, 0, .5);
          context.restore();
        }
        rects.push({ layer: 'resources', lane: kind === 'deposit' ? 200 + symbol.id : kind === 'fish' ? 101 : 100, kind, x: x * scale, y: y * scale, r: symbol.r, count: symbol.count });
        count++;
      }
      return count;
    },
    begin(space) { rects = []; this.space = space; },
    drawDeposits(context, project, scale, width, height) { return this.draw(context, project, scale, width, height, 'deposit'); },
    drawForests(context, project, scale, width, height) { return this.draw(context, project, scale, width, height, 'forest'); },
    drawFishingGrounds(context, project, scale, width, height) { return this.draw(context, project, scale, width, height, 'fish'); },
  };
}
