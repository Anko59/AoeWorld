import { entityIcon } from '/interface/ui-art.js';
import { actorColour } from '/minimap.js';
import { drawPortraitToken } from '/navigation/landscape/units.js';
import { initManagerHover } from '/interface/hierarchy/mount.js';
import { armyTokenManager, stewardTokenManager } from '/interface/hierarchy/sources.js';

export const ARMY_LAYOUT_FIELDS = 15;
export const ARMY_FIELDS = ARMY_LAYOUT_FIELDS + 2;
const states = ['idle', 'marching', 'fighting', 'retreating'];
const stances = ['Aggressive', 'Defensive', 'Stand ground', 'No attack'];
const roles = ['Infantry', 'Archers', 'Cavalry', 'Siege', 'Scouts'];
const waits = ['Training villagers', 'Census busy', 'At capacity', 'No Town Center', 'Food shortage', 'Housing shortage'];
const teamColours = { blue:'#4191f5', red:'#f54141', green:'#32be41', yellow:'#f5dc28', cyan:'#28dcdc', purple:'#af41dc', grey:'#a0a0a0', orange:'#f59128' };

// Retained nodes for authorized reports. Coordinates and hit
// boxes share the exact plane used for ordinary ground orders.
export function initTokens() {
  const layer = document.createElement('div');
  layer.id = 'strategic-tokens'; layer.hidden = true;
  (document.getElementById('playground') ?? document.body).append(layer);
  initManagerHover(layer);
  const nodes = new Map();
  let armies = [], economy = [], bridges = [], roads = [], portraits = new Map(), hits = [];
  const zones = new Map();
  let crossings = new Float64Array(0), roster = '';
  // Roads change independently of moving armies. Keep our own copy of
  // the borrowed WASM view and compare its numbers without serializing.
  function updateCrossings(values) {
    if (values.length === crossings.length && crossings.every((n, i) => Object.is(n, values[i]))) return false;
    crossings = new Float64Array(values);
    bridges = [];
    roads = [];
    for (let at = 0; at + 5 <= crossings.length; at += 5) {
      const x0 = crossings[at], y0 = crossings[at + 1], x1 = crossings[at + 2], y1 = crossings[at + 3];
      if (!Number.isFinite(x0) || !Number.isFinite(y0) || !Number.isFinite(x1) || !Number.isFinite(y1)) continue;
      const kind = crossings[at + 4];
      if ((kind & 255) === 23) {
        const own = (kind >> 8) & 1;
        roads[own] ??= new Path2D();
        roads[own].rect(x0, y0, x1 - x0, y1 - y0);
      } else bridges.push([x0, y0, x1, y1]);
    }
    return true;
  }
  function button(key, className) {
    let node = nodes.get(key);
    if (node) return node;
    node = document.createElement('button');
    node.type = 'button'; node.className = className;
    // Forward native pointer input to the ordinary Rust selection/order path.
    // The layer owns presentation; it has no independent gameplay callback.
    const forward = event => {
      event.preventDefault();
      const scene = document.getElementById('scene');
      const bounds = node.getBoundingClientRect();
      const x = bounds.left + bounds.width / 2, y = bounds.top + bounds.height / 2;
      const init = {
        clientX: x, clientY: y, button: event.button ?? 0,
        ctrlKey: event.ctrlKey, altKey: event.altKey, shiftKey: event.shiftKey,
      };
      scene.dispatchEvent(new PointerEvent('pointerdown', init));
      // Selection completes on release, so a token press is a whole click.
      if (init.button === 0) scene.dispatchEvent(new PointerEvent('pointerup', init));
    };
    node.addEventListener('pointerdown', forward);
    node.addEventListener('click', event => { if (event.detail === 0) forward(event); });
    node.addEventListener('contextmenu', event => event.preventDefault());
    nodes.set(key, node); layer.append(node);
    return node;
  }
  function rows(values, stride) {
    const result = [];
    for (let at = 0; at + stride <= values.length; at += stride) {
      const row = Array.from(values.slice(at, at + stride));
      if (row.slice(0, 4).every(Number.isFinite)) result.push(row);
    }
    return result;
  }
  function place(node, x, y, visible, width, height, id, scale) {
    const sx = x * scale, sy = y * scale;
    node.hidden = !visible;
    if (!visible) return;
    if (node.dataset.at !== `${sx},${sy}`) { node.dataset.at = `${sx},${sy}`; node.style.left = `${sx}px`; node.style.top = `${sy}px`; }
    hits.push({ id, x, y, width: width / scale, height: height / scale });
  }
  return {
    show(value) {
      if (layer.hidden === !value) return;
      layer.hidden = !value; if (!value) hits = [];
    },
    update(a, e, b, art = []) {
      const changed = updateCrossings(b);
      const next = [a, e, art].map(v => Array.from(v).join(',')).join(';');
      if (roster === next) return changed;
      roster = next;
      portraits = new Map(rows(art, 3).map(([id, kind, rgb]) => [id, [kind, rgb]]));
      armies = rows(a, ARMY_LAYOUT_FIELDS); economy = rows(e, 13);
      const live = new Set([...armies.map(r => `a${r[0]}`), ...economy.map(r => `e${r[0]}`)]);
      for (const [key, node] of nodes) if (!live.has(key)) { node.remove(); nodes.delete(key); }
      return true;
    },
    entity(x, y) {
      if (layer.hidden) return NaN;
      // Last drawn nodes are on top, matching DOM paint order.
      return [...hits].reverse().find(h => Math.abs(x - h.x) <= h.width / 2
        && Math.abs(y - h.y) <= h.height / 2)?.id ?? NaN;
    },
    mine() { const c = teamColours[document.getElementById('playground')?.dataset.playerColour] ?? teamColours.blue; return parseInt(c.slice(1), 16); },
    drawRoads(context, project, plane) {
      for (const [own, path] of roads.entries()) {
        if (!path) continue;
        context.save();
        plane();
        context.globalAlpha = own ? .25 : 1;
        context.fillStyle = '#d6b57b';
        context.fill(path);
        context.restore();
      }
      if (!bridges.length) return;
      context.save();
      const decks = new Path2D();
      for (const [x0, y0, x1, y1] of bridges) {
        decks.moveTo(...project([x0, y0]));
        decks.lineTo(...project([x1, y1]));
      }
      context.strokeStyle = '#f8dfac'; context.lineWidth = 4;
      context.lineCap = 'round'; context.stroke(decks);
      context.restore();
    },
    zone(id, vassal, edges) {
      if (!edges.length) {
        zones.delete(id);
        return;
      }
      const path = new Path2D();
      for (let at = 0; at < edges.length; at += 4) {
        path.moveTo(edges[at], edges[at + 1]);
        path.lineTo(edges[at + 2], edges[at + 3]);
      }
      zones.set(id, { vassal, path });
    },
    resetZones() { zones.clear(); },
    drawZones(context, options, plane, zoom) {
      if (!zones.size || !options.ownership) return;
      context.save();
      plane();
      context.globalAlpha = .32;
      context.lineWidth = 1 / (64 * zoom);
      for (const { vassal, path } of zones.values()) {
        context.strokeStyle = vassal ? '#df9dff' : '#eac24d';
        context.stroke(path);
      }
      context.restore();
    },
    draw(context, project, options, scale, width, height, space, artFor) {
      hits = [];
      const holdingColour = teamColours[document.getElementById('playground')?.dataset.playerColour] ?? teamColours.blue;
      const inView = (x, y) => x >= -100 && y >= -60 && x <= width + 100 && y <= height + 60;
      const positions = new Map();
      let grouped = 0;
      // A small screen grid keeps nearby armies and cards individually usable.
      // Selected armies get their anchor first; displaced labels keep a leader
      // line to the actual world position. This never scans gameplay units.
      // Crowded kingdoms shrink Steward plaques to icons so they never hide land.
      const dense = economy.length > 12;
      const density = dense ? 'high' : 'normal';
      if (layer.dataset.density !== density) layer.dataset.density = density;
      const labels = [
        ...armies.filter(() => options.armies).map(r => ({ key: `a${r[0]}`, world: r.slice(1, 3), selected: r[4], owned: r[3], w: 84, h: 38 })),
        ...economy.filter(() => options.economy && !dense).map(r => ({ key: `e${r[0]}`, world: r.slice(2, 4), selected: r[4], owned: 1, w: 118, h: 34 })),
      ].sort((a, b) => b.selected - a.selected || b.owned - a.owned);
      if (dense && options.economy) for (const r of economy) {
        // Keep compact flags tied to their towns. A flag under the scoreboard
        // or dock needs the same placement search as a full card.
        const world = r.slice(2, 4), key = `e${r[0]}`;
        const [ax, ay] = project(world).map(v => v * scale);
        const box = [ax + 18, ay - 59, ax + 58, ay - 21];
        if (space.hud(...box)) {
          labels.push({ key, world, w: 40, h: 38 });
        } else {
          positions.set(key, [(ax + 38) / scale, (ay - 40) / scale]);
          space.take(...box, -3);
        }
      }
      for (const label of labels) {
        const [ax, ay] = project(label.world).map(v => v * scale);
        if (!inView(ax / scale, ay / scale)) continue;
        for (let attempt = 0; attempt < 65; attempt++) {
          const ring = Math.ceil(attempt / 8), angle = (attempt - 1) % 8 * Math.PI / 4;
          const x = Math.max(label.w / 2 + 8, Math.min(width * scale - label.w / 2 - 8, ax + (attempt ? Math.cos(angle) * ring * 92 : 0)));
          const y = Math.max(120 + label.h / 2, Math.min(height * scale - 190 - label.h / 2, ay + (attempt ? Math.sin(angle) * ring * 56 : 0)));
          const box = [x - label.w / 2 - 3, y - label.h / 2 - 3, x + label.w / 2 + 3, y + label.h / 2 + 3];
          if (!space.free(...box)) continue;
          space.take(...box, -3); positions.set(label.key, [x / scale, y / scale]);
          if (Math.hypot(x - ax, y - ay) > 4) {
            context.strokeStyle = '#f4e9bb99'; context.lineWidth = 1;
            context.beginPath(); context.moveTo(ax / scale, ay / scale); context.lineTo(x / scale, y / scale); context.stroke();
          }
          break;
        }
        if (!positions.has(label.key)) grouped++;
      }
      if (layer.dataset.grouped !== String(grouped)) layer.dataset.grouped = String(grouped);
      for (const r of economy) {
        const [id, steward, wx, wy, selected, managed, residents, wait, f, w, g, s, idle] = r;
        const node = button(`e${id}`, 'steward-card');
        const [x, y] = project([wx, wy]);
        const visible = options.economy && inView(x, y) && positions.has(`e${id}`);
        const label = waits[wait] ?? (wait === -1 ? 'Inactive · garrison in Town Center' : 'Evaluating');
        const total = f + w + g + s + idle || 1;
        const signature = [managed, residents, f, w, g, s, idle, wait].join(',');
        if (node.dataset.signature !== signature) {
          node.dataset.signature = signature;
          const part = (n, colour) => `<i style="flex:${n};background:${colour}"></i>`;
          node.innerHTML = `<span class="sc-art">${entityIcon('Steward')}</span><span class="sc-body"><b>${managed < 0 ? '?' : managed}</b><small>${idle} idle</small></span>`
            + `<span class="sc-jobs">${part(f, '#d65c6a')}${part(w, '#c28a4b')}${part(g, '#f0c63e')}${part(s, '#aeb4c0')}${part(idle, '#555')}</span>`;
          node.managerData = stewardTokenManager(r); node.dataset.manager = 'Steward';
          node.dataset.state = wait === -1 ? 'inactive' : wait >= 0 && wait !== 0 ? 'waiting' : 'working';
          node.removeAttribute('title'); node.ariaLabel = `Steward #${steward} · ${managed < 0 ? '?' : managed} managed / ${residents < 0 ? '?' : residents} residents\nObserved jobs: food ${f} · wood ${w} · gold ${g} · stone ${s} · ${idle} idle\n${label}\nClick to select the Town Center and open Steward controls`;
        }
        node.dataset.castle = String(id); node.dataset.steward = String(steward);
        node.setAttribute('aria-pressed', String(!!selected));
        const position = positions.get(`e${id}`) ?? [x, y];
        place(node, ...position, visible, dense ? 40 : 118, dense ? 38 : 34, -id - 1, scale);
      }
      for (const r of armies) {
        const [id, wx, wy, owned, selected, size, state, stance, tx, ty, infantry, archers, cavalry, siege, scouts] = r;
        const [kind, rgb] = portraits.get(id) ?? [-1, null];
        const colour = rgb === null ? holdingColour : actorColour(rgb);
        const counts = [infantry, archers, cavalry, siege, scouts];
        const node = button(`a${id}`, 'army-token');
        const [x, y] = project([wx, wy]);
        const order = owned ? states[state] ?? 'idle' : 'visible enemy';
        const visible = options.armies && inView(x, y) && positions.has(`a${id}`);
        const art = visible ? artFor(kind) : null;
        const signature = [size, order, stance, kind, rgb, !!art, owned, ...counts].join(',');
        if (node.dataset.signature !== signature) {
          const total = counts.reduce((a, b) => a + b, 0);
          node.replaceChildren();
          const glyph = { marching: '➜', fighting: '⚔', retreating: '↩' }[order] ?? '';
          const title = document.createElement('b'); title.textContent = `${size < 0 ? '?' : size}${glyph ? ' ' + glyph : ''}`;
          const mode = document.createElement('small'); mode.textContent = owned ? (stances[stance] ?? '') : 'enemy';
          const portrait = document.createElement('canvas'); portrait.width = portrait.height = 64;
          portrait.className = 'army-portrait';
          drawPortraitToken(portrait.getContext('2d'), 32, 31, 56, 0, colour, art);
          node.style.setProperty('--army-colour', colour);
          const bar = document.createElement('span'); bar.className = 'army-mix';
          counts.forEach((count, i) => {
            const part = document.createElement('i');
            part.style.width = `${total ? count / total * 100 : 0}%`;
            part.style.background = ['#d7c19c', '#7ed19a', '#85bdf0', '#e6a177', '#dedc7a'][i];
            bar.append(part);
          });
          node.append(portrait, title, mode, bar); node.dataset.signature = signature;
          node.managerData = armyTokenManager(r); node.dataset.manager = node.managerData ? 'General' : '';
          node[node.managerData ? 'ariaLabel' : 'title'] = `General #${id} · ${order} · ${stances[stance] ?? 'unknown stance'}\n${size < 0 ? 'Enemy army details unknown' : roles.map((name, i) => `${name}: ${counts[i]}`).join(' · ')}\nClick to select · right-click ground to march · Alt: General alone`;
        }
        node.dataset.entity = String(id); node.dataset.owned = String(!!owned); node.dataset.order = order;
        node.setAttribute('aria-pressed', String(!!selected));
        if (visible && owned && Number.isFinite(tx) && Number.isFinite(ty)) {
          const [ex, ey] = project([tx, ty]);
          const dx = ex - x, dy = ey - y, distance = Math.hypot(dx, dy);
          if (distance > 1) {
            const length = Math.min(distance, 140 / scale), ux = dx / distance, uy = dy / distance;
            const ax = x + ux * length, ay = y + uy * length;
            context.strokeStyle = '#fff2b0'; context.lineWidth = selected ? 3 : 2;
            context.beginPath(); context.moveTo(x, y); context.lineTo(ax, ay);
            context.moveTo(ax - ux * 9 - uy * 5, ay - uy * 9 + ux * 5);
            context.lineTo(ax, ay); context.lineTo(ax - ux * 9 + uy * 5, ay - uy * 9 - ux * 5); context.stroke();
          }
        }
        const position = positions.get(`a${id}`) ?? [x, y];
        place(node, ...position, visible, 84, 38, id, scale);
      }
    },
  };
}
