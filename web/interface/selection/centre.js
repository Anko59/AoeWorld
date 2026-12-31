import { buildingRule, isBuilding, tradeSite, unitCommandRules } from '../menu/catalog.js';
import { describeBuilding, describeSelection } from '../menu/selection.js';
import { scoutTask } from '../menu/commands.js';
import { byId, selectionCard } from '../menu/render.js';
import { productionRows } from '../menu/production.js';
import { renderVillagerJobs, villagerSelection } from './jobs.js';
import { paintStatSeal } from './stat-seal.js';
import { armyRecord, bindArmy } from './army/view.js';
import { councilSeats } from '/interface/hierarchy/seats.js';
import { onRecordTotals } from '/interface/combat-statistics.js';

const STANCES = ['Aggressive', 'Defensive', 'Stand Ground', 'No Attack'];
const ORDERS = {
  move: 'Move', 'attack-move': 'Attack-move', patrol: 'Patrol', build: 'Place building',
  unload: 'Unload', garrison: 'Garrison', 'captain-pacify': 'Pacify',
};
const VIEWS = ['overview', 'details'];
const OVERVIEW_CHIPS = 3;
const compact = new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 2 });
const amount = value => value == null ? '—' : compact.format(value).toLowerCase();

const KILLS = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M12 3a8 8 0 00-5 14v3h10v-3a8 8 0 00-5-14z" fill="currentColor"/><circle cx="9" cy="11" r="1.8" fill="#000"/><circle cx="15" cy="11" r="1.8" fill="#000"/></svg>';
const RAZES = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M4 21V9l3-2v3l3-2v3l3-2v12M15 21v-8l5 3v5" fill="none" stroke="currentColor" stroke-width="2"/><path d="M14 4l2 3m3-4l-1 4" stroke="#a3311f" stroke-width="2"/></svg>';
const LOST = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M12 21s-7-4.5-7-10a4 4 0 017-2.5A4 4 0 0119 11c0 5.5-7 10-7 10z" fill="#a3311f"/></svg>';
const stat = name => `<i class="stat-icon" style="--stat:var(--ui-stat-${name})" aria-hidden="true"></i>`;
const RECORD = [
  ['kills', 'kills', KILLS, false], ['razes', 'razes', RAZES, false],
  ['dealt', 'dealt', stat('damage'), true], ['taken', 'taken', stat('hp'), true],
  ['value', 'value', stat('gold'), false], ['lost', 'lost', LOST, true],
];

const selection = () => document.getElementById('selection');
const remembered = new Map();
let view = 'overview', kind = '', model = null, totals = null;
let chipKey = '', recordKey = '';

function setSelectionView(next) {
  if (!VIEWS.includes(next) || next === view) return;
  view = next;
  if (model) remembered.set(model.type, view);
  paint();
}

export function chipsFor(card, scene, selected) {
  const chips = [];
  const group = card.type === 'units';
  const idle = group ? selected.filter(actor => actor.task === 'Idle').length : 0;
  const tasks = group ? new Set(selected.map(actor => actor.task).filter(task => task && task !== 'Idle')) : null;
  const current = group ? tasks.size > 1 ? 'Mixed orders' : [...tasks][0] : card.task;
  const order = card.building ? card.task : ORDERS[scene.dataset.orderMode] ?? current;
  if (order) chips.push({ label: order, current: true });
  // A trader on a route carries the gold its leg will pay.
  const traders = selected.filter(actor => actor.owned && tradeSite[actor.kind]);
  const routes = traders.filter(actor => actor.resource === 'gold' && actor.amount > 0);
  if (routes.length) {
    const pay = routes.reduce((sum, actor) => sum + actor.amount, 0);
    chips.push({ label: routes.length === 1 ? `Trade route: ${pay} gold per trip` : `${routes.length} trade routes: ${pay} gold per trip` });
  }
  const waits = traders.find(actor => actor.task === 'Idle' && !(actor.amount > 0));
  if (waits) chips.push({ label: `No trade: needs a route to a friend's ${tradeSite[waits.kind]}` });
  // The stance is '' when the selection mixes stances or holds no fighter.
  const stance = scene.dataset.selectedStance ? STANCES[Number(scene.dataset.selectedStance)] : '';
  if (!card.building && stance) chips.push({ label: stance });
  if (group) chips.push({ label: idle + ' idle' });
  return chips;
}

function paintChips(chips) {
  const host = document.getElementById('selection-chips');
  if (!host) return;
  const shown = view === 'overview' ? chips.slice(0, OVERVIEW_CHIPS) : chips;
  const key = JSON.stringify(shown);
  if (key === chipKey) return;
  chipKey = key;
  host.replaceChildren(...shown.map(chip => {
    const node = document.createElement('span');
    node.className = 'chip' + (chip.current ? ' ord' : '');
    node.textContent = chip.label;
    return node;
  }));
}

function paintRecord() {
  const host = document.getElementById('selection-record');
  if (!host || !model) return;
  const cells = RECORD.map(([key, label, icon, detail]) => {
    const value = key === 'value' ? model.value : totals?.[key];
    return { key, label, icon, detail, text: amount(value) };
  });
  const html = cells.map(cell => `<span role="listitem" class="rec-cell${cell.detail ? ' detail' : ''}" title="${cell.label}">${cell.icon}<b>${cell.text}</b><small>${cell.label}</small></span>`).join('');
  if (html === recordKey) return;
  recordKey = html;
  host.innerHTML = html;
}

function paintTabs() {
  for (const button of document.querySelectorAll('#selection-tabs [role=tab]')) {
    const on = button.dataset.view === view;
    button.setAttribute('aria-selected', String(on));
    button.tabIndex = on ? 0 : -1;
  }
  if (selection().dataset.view !== view) selection().dataset.view = view;
}

function paint() {
  if (!model) return paintTabs();
  if (model.type !== kind) {
    kind = model.type;
    view = remembered.get(kind) ?? 'overview';
    chipKey = recordKey = '';
  }
  paintTabs();
  paintChips(model.chips);
  paintRecord();
}

// The resources the owned selection cost to replace, summed over its four kinds.
function actorCost(kind, rules) {
  if (!isBuilding(kind)) return unitCommandRules(kind, rules.unitRules)?.cost;
  return buildingRule(kind, rules.buildings)?.cost;
}

function selectionValue(selected, rules) {
  let total = 0;
  for (const actor of selected) {
    if (!actor.owned) continue;
    const cost = actorCost(actor.kind, rules);
    if (cost) total += cost.reduce((sum, amount) => sum + amount, 0);
  }
  return total;
}

// Group details summarize the same actors that own the individual tokens.
function groupReport(selected, card) {
  if (card.type !== 'units') return '';
  const workers = villagerSelection(selected);
  let hp = 0, maximum = 0, attack = 0, carried = 0, capacity = 0;
  for (const actor of selected) {
    hp += actor.hp;
    maximum += actor.maxHp;
    attack += actor.attack;
    carried += actor.amount ?? 0;
    capacity += actor.capacity ?? 0;
  }
  const stat = workers ? `Baskets ${carried} / ${capacity}` : `Attack ${attack}`;
  return `${hp} / ${maximum} HP · ${stat}`;
}

// What both sides read on a seat that is being taken.
export function siegeLines(card, { whose, occupation, held }) {
  const lines = {};
  if (occupation) lines.task = `${whose === 1 ? 'Being taken by the enemy' : 'Being taken'} · ${occupation}%`;
  if (whose === 2 && held) lines.hint = 'Soldiers hold their fire here: stand beside it with no defender near for 20 seconds to take it';
  if (whose === 3) lines.hint = 'Your soldiers will raze it';
  return lines;
}

// A single pass owns the identity, record and active sheet. Each presenter
// receives the same snapshot, including an empty one when selection clears.
export function selectionCentre(send) {
  const identity = selectionCard();
  const production = productionRows(send);
  const council = councilSeats(send);
  byId('selected-icons').addEventListener('click', event => {
    const unit = event.target.closest('.unit-token[data-unit-id]');
    if (!unit) return;
    const grouped = event.ctrlKey || unit.classList.contains('unit-group');
    send(16, Number(event.shiftKey) + 2 * Number(grouped), Number(unit.dataset.unitId));
  });
  // Stack clicks reuse portrait action 16 (army/view.js); class stacks unfold there.
  const armyHost = byId('selected-stacks');
  if (armyHost) bindArmy(armyHost, send);
  for (const button of document.querySelectorAll('#selection-tabs [role=tab]')) {
    button.addEventListener('click', () => setSelectionView(button.dataset.view));
  }
  // Tab flips the view while the centre has the keyboard (no text field is active).
  document.addEventListener('keydown', event => {
    if (event.key !== 'Tab' || event.ctrlKey || event.altKey || event.metaKey || !model) return;
    const active = document.activeElement;
    const inCentre = !active || active === document.body || Boolean(active.closest?.('#selection'));
    if (!inCentre || active?.matches?.('input, textarea, select, [contenteditable=true]')) return;
    event.preventDefault();
    setSelectionView(view === 'overview' ? 'details' : 'overview');
  });
  const size = document.getElementById('selection-size');
  size.addEventListener('click', () => {
    const compact = selection().toggleAttribute('data-minimized');
    size.setAttribute('aria-pressed', String(compact));
    size.setAttribute('aria-label', compact ? 'Expand selection' : 'Minimize selection');
    size.textContent = compact ? '+' : '−';
  });
  onRecordTotals(next => {
    totals = next;
    paintRecord();
    if (armyHost) armyRecord(armyHost, next);
  });

  return (snapshot, resource, state, rules, scene, shelter = {}) => {
    const { selected } = snapshot;
    const card = describeSelection(selected, resource, rules.unitRules);
    production(state, card, snapshot);
    council(card, state.progress, shelter.inside ?? [], snapshot.queue);
    if (card.building && card.count === 1) {
      card.load = describeBuilding(card, rules.buildings[state.kind], state.tower, snapshot.upkeep);
    }
    card.task = scoutTask(card, state);
    if (state.cargo !== null) card.load = `${state.cargo}/${state.transportCapacity} passengers`;
    if (card.owned && card.count === 1) {
      if (shelter.king != null) {
        card.task = 'Capital · King seated';
        card.hint = 'Your King is here. Losing it loses your kingdom.';
      } else if (shelter.exile >= 0 && ['King', 'TownCenter', 'Castle'].includes(card.kind)) {
        const time = Math.floor(shelter.exile / 60) + ':' + String(shelter.exile % 60).padStart(2, '0');
        card.task = shelter.exile ? 'Exile in ' + time : 'King in exile';
        card.load = shelter.exile ? 'Seat the King before your domains lose protection' : 'Enemy soldiers can take even your managed seats';
      }
    }
    if (card.building && card.count === 1) Object.assign(card, siegeLines(card, shelter));
    identity(card, selected, kind => actorCost(kind, rules)?.reduce((sum, amount) => sum + amount, 0));
    const report = byId('group-report');
    const summary = groupReport(selected, card);
    if (report.textContent !== summary) report.textContent = summary;
    renderVillagerJobs(selected, snapshot, job => send(29, job));
    // An enemy's price follows its own civilisation, which this client does not know.
    paintStatSeal(card, card.first && card.type !== 'enemy' ? actorCost(card.kind, rules) : null);
    model = { chips: chipsFor(card, scene, selected), value: selectionValue(selected, rules), type: card.type };
    paint();
    if (!card.count) model = null;
    return card;
  };
}
