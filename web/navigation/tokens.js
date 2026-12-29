import { entityIcon } from '/interface/ui-art.js';
import { actorColour } from '/minimap.js';
import { drawPortraitToken } from '/navigation/landscape/units.js';
import { createRoads } from '/navigation/roads.js';
import { initManagerHover } from '/interface/hierarchy/mount.js';
import { OWN } from '/navigation/landscape/layout/group.js';
import { workLabel } from '/navigation/landscape/seats/rules.js';
import { armyTokenManager, stewardTokenManager } from '/interface/hierarchy/sources.js';

export const ARMY_LAYOUT_FIELDS = 15;
export const ARMY_FIELDS = ARMY_LAYOUT_FIELDS + 2;
const states = ['idle', 'marching', 'fighting', 'retreating'];
const stances = ['Aggressive', 'Defensive', 'Stand ground', 'No attack'];
const roles = ['Infantry', 'Archers', 'Cavalry', 'Siege', 'Scouts'];
const waits = ['Training villagers', 'Census busy', 'At capacity', 'No Town Center', 'Food shortage', 'Housing shortage'];
const teamColours = { blue:'#4191f5', red:'#f54141', green:'#32be41', yellow:'#f5dc28', cyan:'#28dcdc', purple:'#af41dc', grey:'#a0a0a0', orange:'#f59128' };

// Managers are one lane of the shared grouping rule: a card when alone, one
// card with one portrait and a written count per role when several stand close.
export const managerRule = {
  open: item => ({ members: [item] }),
  join(group, other) { group.members.push(...other.members ?? [other]); },
};
// Width and height in CSS px, the only place that sets them. The bar of jobs or
// income has its own strip below the text.
const CARDS = { Governor: [148, 46], Steward: [148, 46], General: [84, 38], Vassal: [124, 36] };
const rolesOf = group => Object.keys(CARDS).map(role => [role, group.members.filter(m => m.role === role).length]).filter(([, n]) => n);
// What the seated Stewards of a group look after together: men, idle men and their jobs.
export function crewOf(group) {
  const rows = group.members.filter(m => m.role === 'Steward' && m.row[0] >= 0).map(m => m.row);
  const sum = at => rows.reduce((n, row) => n + Math.max(0, row[at]), 0);
  return rows.length ? { men: sum(5), idle: sum(12), jobs: [8, 9, 10, 11, 12].map(sum), unknown: rows.some(row => row[5] < 0) } : null;
}
const COLOURS = ['#d65c6a', '#c28a4b', '#f0c63e', '#aeb4c0', '#555'];
const mixBar = parts => `<span class="sc-jobs">${parts.map((n, i) => `<i style="flex:${n};background:${COLOURS[i]}"></i>`).join('')}</span>`;
function cardSize(group) {
  if (group.members.length === 1) return CARDS[group.members[0].role];
  const roles = rolesOf(group), lines = 15 * Math.max(2, roles.length);
  return roles.some(([role]) => role === 'Steward') ? [168, lines + 36] : [122, lines + 12];
}
export function managerBox(group) {
  const [width, height] = cardSize(group);
  return { half: width / 2 + 3, above: height / 2 + 3, below: height / 2 + 3 };
}

// Retained nodes for authorized reports. Coordinates and hit
// boxes share the exact plane used for ordinary ground orders.
export function initTokens() {
  const layer = document.createElement('div');
  layer.id = 'strategic-tokens'; layer.hidden = true;
  (document.getElementById('playground') ?? document.body).append(layer);
  initManagerHover(layer);
  const nodes = new Map();
  let armies = [], economy = [], seats = [], afoot = [], version = 0, bridges = [], portraits = new Map(), hits = [];
  let crossings = new Float64Array(0), roster = '', laid = 0;
  const roads = createRoads();
  // Roads change independently of moving armies. Keep our own copy of
  // the borrowed WASM view and compare its numbers without serializing.
  function updateCrossings(values) {
    if (!values) return false;
    let same = values.length === crossings.length;
    for (let at = 0; same && at < values.length; at++) same = Object.is(crossings[at], values[at]);
    if (same) return false;
    crossings = new Float64Array(values);
    bridges = [];
    const tiles = [[], []];
    for (let at = 0; at + 5 <= crossings.length; at += 5) {
      const x0 = crossings[at], y0 = crossings[at + 1], x1 = crossings[at + 2], y1 = crossings[at + 3];
      if (!Number.isFinite(x0) || !Number.isFinite(y0) || !Number.isFinite(x1) || !Number.isFinite(y1)) continue;
      const kind = crossings[at + 4];
      if ((kind & 255) === 23) tiles[(kind >> 8) & 1].push(x0, y0, x1, y1);
      else bridges.push([x0, y0, x1, y1]);
    }
    roads.set(tiles, bridges); laid++;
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
  function place(node, { x, y, group }, id, scale) {
    const [width, height] = cardSize(group);
    node.hidden = false;
    node.style.width = `${width}px`; node.style.height = `${height}px`;
    if (node.dataset.at !== `${x},${y}`) { node.dataset.at = `${x},${y}`; node.style.left = `${x}px`; node.style.top = `${y}px`; }
    if (id !== null) hits.push({ id, x: x / scale, y: y / scale, width: width / scale, height: height / scale });
  }
  // Several managers: who they are and how many. A click goes there, where they split.
  function drawGroup(key, symbol, scale) {
    const node = button(key, 'manager-group'), roles = rolesOf(symbol.group), crew = crewOf(symbol.group);
    // Managers of one building never split: their card selects the building.
    const [{ seat }] = symbol.group.members, shared = seat >= 0 && symbol.group.members.every(m => m.seat === seat);
    const signature = [...roles, shared, ...crew ? [crew.men, crew.jobs, crew.unknown] : []].join(';');
    if (node.dataset.signature !== signature) {
      node.dataset.signature = signature; node.dataset.reports = String(symbol.group.members.length);
      const most = roles.reduce((a, b) => b[1] > a[1] ? b : a)[0], lines = roles.map(([role, n]) => `${n} ${role}${n > 1 ? 's' : ''}`);
      const number = n => n.toLocaleString('en'), [food, wood, gold, stone] = crew?.jobs ?? [];
      const men = crew && `${number(crew.men)}${crew.unknown ? '+' : ''} workers, ${number(crew.idle)} idle`;
      node.innerHTML = `<span class="sc-art">${entityIcon(most)}</span><span>${lines.map(line => `<b>${line}</b>`).join('')}${crew ? `<small>${men}</small>` : ''}</span>${crew ? mixBar(crew.jobs) : ''}`;
      node.ariaLabel = `${lines.join(', ')}${crew ? `\n${men}\nObserved jobs: food ${food} · wood ${wood} · gold ${gold} · stone ${stone}` : ''}\nClick to ${shared ? 'select their building' : 'go there'}`;
    }
    node.setAttribute('aria-pressed', String(symbol.group.members.some(m => m.selected)));
    place(node, symbol, shared ? -seat - 1 : null, scale);
  }
  function drawSteward(key, symbol, r, scale) {
    const [id, steward, , , selected, managed, residents, wait, f, w, g, s, idle] = r;
    const node = button(key, 'steward-card'), walks = id < 0;
    const label = waits[wait] ?? (wait === -1 ? 'Inactive · garrison in Town Center' : 'Evaluating');
    const signature = [walks, managed, residents, f, w, g, s, idle, wait].join(',');
    if (node.dataset.signature !== signature) {
      node.dataset.signature = signature; node.dataset.reports = '1';
      node.innerHTML = `<span class="sc-art">${entityIcon('Steward')}</span><span class="sc-body"><b>Steward</b>${managed < 0 ? '' : `<small>${walks ? 'on the way' : `${managed} workers, ${idle} idle`}</small>`}</span>`
        + mixBar([f, w, g, s, idle]);
      node.managerData = stewardTokenManager(r); node.dataset.manager = 'Steward';
      node.dataset.state = wait === -1 ? 'inactive' : wait >= 0 && wait !== 0 ? 'waiting' : 'working';
      node.ariaLabel = walks ? `Steward #${steward} · on the way\nClick to select the Steward` : `Steward #${steward} · ${managed < 0 ? '?' : managed} managed / ${residents < 0 ? '?' : residents} residents\nObserved jobs: food ${f} · wood ${w} · gold ${g} · stone ${s} · ${idle} idle\n${label}\nClick to select the Town Center and open Steward controls`;
    }
    node.dataset.castle = String(id); node.dataset.steward = String(steward);
    node.setAttribute('aria-pressed', String(!!selected));
    place(node, symbol, walks ? steward : -id - 1, scale);
  }
  function drawVassal(key, symbol, { building, work }, scale) {
    const node = button(key, 'steward-card'), label = work ? workLabel(work.kind) : 'no work';
    if (node.dataset.signature !== label) {
      node.dataset.signature = label; node.dataset.reports = '1';
      node.innerHTML = `<span class="sc-art">${entityIcon('Vassal')}</span><span class="sc-body"><b>Vassal</b><small>${label}</small></span>`;
      node.ariaLabel = `Vassal · ${work ? `building: ${label}` : label}\nClick to select the Castle`;
    }
    place(node, symbol, -building - 1, scale);
  }
  // The bar is what the province brought in over the last minute. A Governor
  // who walks is selected directly, a seated one through the building.
  function drawGovernor(key, symbol, { building, unit, stewards, income }, scale) {
    const node = button(key, 'steward-card'), seated = building >= 0;
    const signature = [seated, stewards, ...income].join();
    if (node.dataset.signature !== signature) {
      node.dataset.signature = signature; node.dataset.reports = '1';
      const said = !seated ? 'on the way' : stewards < 0 ? 'settling in' : `${stewards} Steward${stewards === 1 ? '' : 's'}`;
      node.innerHTML = `<span class="sc-art">${entityIcon('Governor')}</span><span class="sc-body"><b>Governor</b><small>${said}</small></span>${mixBar(income)}`;
      const [food, wood, gold, stone] = income;
      node.ariaLabel = `Governor · ${said}\nBrought in last minute: food ${food} · wood ${wood} · gold ${gold} · stone ${stone}\nClick to select ${seated ? 'the building of the seat' : 'the Governor'}`;
    }
    place(node, symbol, seated ? -building - 1 : unit, scale);
  }
  function drawGeneral(context, key, symbol, r, scale, artFor) {
    const [id, wx, wy, , selected, size, state, stance, tx, ty, ...counts] = r;
    const [kind, rgb] = portraits.get(id) ?? [-1, null];
    const colour = rgb === null ? teamColours[document.getElementById('playground')?.dataset.playerColour] ?? teamColours.blue : actorColour(rgb);
    const node = button(key, 'army-token'), order = states[state] ?? 'idle', art = artFor(kind);
    const signature = [size, order, stance, kind, rgb, !!art, ...counts].join(',');
    if (node.dataset.signature !== signature) {
      const total = counts.reduce((a, b) => a + b, 0);
      node.replaceChildren();
      const glyph = { marching: '➜', fighting: '⚔', retreating: '↩' }[order] ?? '';
      const title = document.createElement('b'); title.textContent = `${size < 0 ? '?' : size}${glyph ? ' ' + glyph : ''}`;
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
      node.append(portrait, title, bar); node.dataset.signature = signature; node.dataset.reports = '1';
      node.managerData = armyTokenManager(r); node.dataset.manager = 'General';
      node.ariaLabel = `General #${id} · ${order} · ${stances[stance] ?? 'unknown stance'}\n${roles.map((name, i) => `${name}: ${counts[i]}`).join(' · ')}\nClick to select · right-click ground to march · Alt: General alone`;
    }
    node.dataset.entity = String(id); node.dataset.owned = 'true'; node.dataset.order = order;
    node.setAttribute('aria-pressed', String(!!selected));
    if (Number.isFinite(tx) && Number.isFinite(ty)) {
      // The board's unit is the screen distance of one tile along each axis.
      const { gx, gy, unit } = symbol, ex = (tx - wx - ty + wy) * unit, ey = (tx - wx + ty - wy) * unit / 2;
      const distance = Math.hypot(ex, ey);
      if (distance > 1) {
        const length = Math.min(distance, 140), ux = ex / distance, uy = ey / distance;
        const ax = gx + ux * length, ay = gy + uy * length;
        context.strokeStyle = '#fff2b0'; context.lineWidth = selected ? 3 : 2;
        context.beginPath(); context.moveTo(gx, gy); context.lineTo(ax, ay);
        context.moveTo(ax - ux * 9 - uy * 5, ay - uy * 9 + ux * 5);
        context.lineTo(ax, ay); context.lineTo(ax - ux * 9 + uy * 5, ay - uy * 9 - ux * 5); context.stroke();
      }
    }
    place(node, symbol, id, scale);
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
      version++;
      return true;
    },
    // Your seated Vassals, your Governors and your Stewards on foot, as parseSeats
    // reads them. Seated Stewards come with their crews through update().
    seated(rows) {
      seats = rows.filter(row => row.role === 'Vassal' || row.role === 'Governor');
      afoot = rows.filter(row => row.role === 'Steward' && row.building < 0)
        .map(({ unit, x, y }) => [-1, unit, x, y, 0, 0, -1, -1, 0, 0, 0, 0, 0]);
      version++;
    },
    get version() { return version; },
    // Changes whenever a road, wall or bridge does.
    get roads() { return laid; },
    // Your managers as items of the grouping rule.
    managers(options) {
      const item = (role, id, x, y, selected, row, seat = -1) => ({ role, id, x, y, selected: !!selected, row, seat, side: OWN, weight: 1 });
      return [
        ...options.economy ? economy.map(r => item('Steward', r[0], r[2], r[3], r[4], r, r[0])) : [],
        ...options.economy ? afoot.map(r => item('Steward', r[1], r[2], r[3], false, r)) : [],
        ...options.economy ? seats.map(v => item(v.role, v.role === 'Vassal' ? v.building : v.unit, v.x, v.y, false, v, v.building)) : [],
        ...options.armies ? armies.filter(r => r[3]).map(r => item('General', r[0], r[1], r[2], r[4], r)) : [],
      ];
    },
    entity(x, y) {
      if (layer.hidden) return NaN;
      // Last drawn nodes are on top, matching DOM paint order.
      return [...hits].reverse().find(h => Math.abs(x - h.x) <= h.width / 2
        && Math.abs(y - h.y) <= h.height / 2)?.id ?? NaN;
    },
    mine() { const c = teamColours[document.getElementById('playground')?.dataset.playerColour] ?? teamColours.blue; return parseInt(c.slice(1), 16); },
    release: roads.release,
    drawRoads(context, project, plane) {
      context.save();
      plane();
      const matrix = context.getTransform();
      context.restore();
      roads.draw(context, matrix);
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
    // Draws the manager symbols of the board as cards.
    draw(context, symbols, scale, artFor) {
      hits = [];
      const drawn = new Set();
      for (const symbol of symbols) {
        const { members } = symbol.group, [first] = members;
        const key = members.length > 1 ? `g${first.role}${first.id}` : `${first.role}${first.id}`;
        drawn.add(key);
        if (members.length > 1) drawGroup(key, symbol, scale);
        else if (first.role === 'Steward') drawSteward(key, symbol, first.row, scale);
        else if (first.role === 'Governor') drawGovernor(key, symbol, first.row, scale);
        else if (first.role === 'Vassal') drawVassal(key, symbol, first.row, scale);
        else drawGeneral(context, key, symbol, first.row, scale, artFor);
      }
      for (const [key, node] of nodes) if (!drawn.has(key)) { node.remove(); nodes.delete(key); }
    },
  };
}
