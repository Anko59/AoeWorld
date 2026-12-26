import { unitCodes, unitKind, names } from '/interface/menu/catalog.js';
import { icon, entityIcon, techIds } from '/interface/ui-art.js';
import { initFarBuilding } from '/navigation/building.js';
import { initProduction } from '/navigation/production.js';
import { applyFarArt } from '/navigation/cockpit/art.js';
import { initResearch } from '/navigation/cockpit/research.js';
import { initTrade } from '/navigation/cockpit/trade.js';
import { initStatistics } from '/navigation/cockpit/statistics.js';

const tabs = [
  ['build', 'Build', () => icon('commands', 'build', 'towncenter'), 'Build · place any building from here'],
  ['train', 'Train', () => entityIcon('Militia'), 'Train units and send them to a destination'],
  ['research', 'Research', () => icon('technologies', techIds[22] ?? 22, 'technology'), 'Research technologies at your buildings'],
  ['trade', 'Trade', () => entityIcon('Market'), 'Market · buy and sell wood, food and stone'],
  ['stats', 'Stats', () => icon('resources', 'population', 'villager'), 'Resource and army history'],
];
const titles = { build: 'Build', train: 'Train units', research: 'Research', trade: 'Market', stats: 'Kingdom history' };

// One retained dock: an icon rail and one drawer. Values are reports, never
// estimates from stock changes.
export function initCockpit(changed = () => {}) {
  applyFarArt();
  const link = document.createElement('link');
  link.rel = 'stylesheet'; link.href = '/navigation/cockpit/panel.css'; document.head.append(link);
  const panel = document.createElement('aside');
  panel.id = 'strategic-cockpit'; panel.hidden = true;
  panel.setAttribute('aria-label', 'Kingdom cockpit');
  panel.innerHTML = `<nav class="far-rail far-stone" role="tablist" aria-label="Kingdom controls">${tabs.map(([id, name, art, hint]) =>
    `<button type="button" class="far-tab" role="tab" data-tab="${id}" aria-selected="false" aria-controls="cockpit-details" title="${hint}">${art()}<span>${name}</span></button>`).join('')}</nav>
    <section id="cockpit-details" class="far-drawer far-frame" aria-label="Kingdom controls">
      <header><b data-title></b><button type="button" data-collapse aria-label="Collapse kingdom controls" aria-expanded="true">‹</button></header>
      ${tabs.map(([id]) => `<div class="far-body" data-body="${id}" hidden></div>`).join('')}
    </section>`;
  document.body.append(panel);
  const details = panel.querySelector('#cockpit-details');
  const body = id => panel.querySelector(`[data-body="${id}"]`);
  const production = initProduction(changed);
  body('train').append(production.form);
  const building = initFarBuilding(body('build'));
  const research = initResearch(body('research'));
  const trade = initTrade(body('trade'));
  const statistics = initStatistics(body('stats'));
  let collapsed = true, active = 'build', identity = '', touched = false, session = null, latest = [];
  const toggle = panel.querySelector('[data-collapse]');
  function select(id, open = true) {
    active = id;
    for (const [tab] of tabs) {
      panel.querySelector(`[data-tab="${tab}"]`).setAttribute('aria-selected', String(tab === id && open));
      body(tab).hidden = tab !== id;
    }
    panel.querySelector('[data-title]').textContent = titles[id];
    collapse(!open);
    statistics.show(open && id === 'stats' && !panel.hidden);
  }
  function collapse(value) {
    collapsed = value; details.hidden = value;
    toggle.setAttribute('aria-expanded', String(!value));
    panel.dataset.collapsed = String(value);
  }
  const persist = () => {
    if (!identity) return;
    try { sessionStorage.setItem('aoeworld.cockpit-layout', JSON.stringify({ identity, collapsed, tab: active })); } catch { /* In-memory choice remains usable. */ }
  };
  function choose(id, open) {
    touched = !identity;
    select(id, open);
    // A direct far-view link can show the panel before Welcome stores the token.
    if (touched) void restore();
    else persist();
    changed();
  }
  panel.querySelectorAll('[data-tab]').forEach(tab => tab.addEventListener('click', () =>
    choose(tab.dataset.tab, collapsed || active !== tab.dataset.tab)));
  toggle.addEventListener('click', () => choose(active, false));
  function fnv(text) {
    let a = 0x811c9dc5, b = 0x01000193;
    for (let i = 0; i < text.length; i++) { a = Math.imul(a ^ text.charCodeAt(i), 0x01000193) >>> 0; b = Math.imul(b ^ a, 0x85ebca6b) >>> 0; }
    return a.toString(16).padStart(8, '0') + b.toString(16).padStart(8, '0');
  }
  async function restore() {
    let token = '';
    try { token = localStorage.getItem('aoeworld.resume-token') ?? ''; } catch { /* In-memory fallback. */ }
    if (token === session?.token) return;
    const current = { token };
    session = current;
    identity = '';
    if (!token) return;
    let key;
    try {
      // crypto.subtle exists only on secure origins; others use a local fallback key.
      key = Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(token))),
        b => b.toString(16).padStart(2, '0')).join('');
    } catch { key = 'fnv:' + fnv(token); }
    // A reset can start another lookup for the same seat before the digest resolves.
    if (current !== session) return;
    identity = key;
    // A choice made before the session token existed is the user's latest and must win over an older save.
    if (touched) { touched = false; persist(); return; }
    let saved;
    try { saved = JSON.parse(sessionStorage.getItem('aoeworld.cockpit-layout') ?? 'null'); } catch { /* Default layout. */ }
    if (saved?.identity === identity) {
      const next = tabs.some(([id]) => id === saved.tab) ? saved.tab : 'build';
      if (next !== active || saved.collapsed !== collapsed) { select(next, saved.collapsed !== true); changed(); }
    }
  }
  let signature = '';
  const number = value => Number.isFinite(value) ? value.toLocaleString('en-US') : '?';
  function text(selector, value) {
    const node = panel.querySelector(selector);
    if (node && node.textContent !== value) node.textContent = value;
  }
  function update(values = [], census = []) {
    production.ready(Number.isFinite(values[4]) && document.getElementById('connection')?.textContent === 'connected');
    latest = values;
    const share = !Number.isFinite(values[11]) ? '?' : values[11] === 0 && values[10] > 0
      ? '<0.0001' : (values[11] / 10000).toFixed(values[11] > 0 && values[11] < 100 ? 4 : 2);
    text('[data-land]', `${number(values[10])} tiles · ${share}% of map`);
    text('[data-land-coverage]', values[12] === 0 ? 'Boundary drawn in coarse cells; area total is exact.' : '');
    const rows = [];
    let total = 0;
    for (let code = 0; code < Math.min(census.length, unitCodes); code++) {
      const count = census[code];
      if (!Number.isInteger(count) || count <= 0) continue;
      const kind = unitKind(code);
      rows.push([kind, names[kind] ?? kind, count]);
      total += count;
    }
    const known = census.length === unitCodes;
    const next = JSON.stringify([known, rows]);
    if (next !== signature) {
      signature = next;
      const title = document.createElement('b');
      title.textContent = `Army · ${known ? number(total) : '?'}`;
      panel.querySelector('.cockpit-army').replaceChildren(title, ...rows.map(([kind, name, count]) => {
        const cell = document.createElement('span');
        cell.innerHTML = entityIcon(kind);
        cell.append(` ${name}: ${number(count)}`);
        return cell;
      }));
    }
  }
  select('build', false);
  return { update, production, building,
    commerce(report) {
      research.update(report); trade.update(report, latest);
    },
    mount() {
      const dock = document.createElement('div');
      dock.id = 'far-dock'; dock.hidden = true;
      for (const id of ['strategic-layers', 'strategic-views']) {
        const node = document.getElementById(id);
        if (!node) continue;
        const row = document.createElement('div'); row.className = 'dock-row far-stone';
        row.append(node); dock.append(row);
      }
      document.body.append(dock);
      new ResizeObserver(([entry]) => {
        const height = entry.contentRect.height;
        if (height) document.documentElement.style.setProperty('--far-dock-height', `${height}px`);
      }).observe(dock);
      this.dock = dock;
    },
    show(value) { if (value) void restore(); panel.hidden = !value; statistics.show(value && !collapsed && active === 'stats'); if (this.dock) this.dock.hidden = !value; production.show(value); building.show(value); },
    reset() {
      session = null; touched = false; identity = '';
      select('build', false); signature = ''; statistics.reset(); production.reset(true); building.reset(); update();
      // A paused reconnect may not produce another frame to call show().
      if (!panel.hidden) void restore();
    } };
}
