import { onRecordTotals } from '/interface/combat-statistics.js';

// The selection centre's shell (Story #1987, Task #1989): identity column with
// the record, the order chips, and the Overview | Details tabs. The content slot
// stays with the panels that already render there.

const STANCES = ['Aggressive', 'Defensive', 'Stand Ground', 'No Attack'];
const ORDERS = {
  move: 'Move', 'attack-move': 'Attack-move', patrol: 'Patrol', build: 'Place building',
  unload: 'Unload', garrison: 'Garrison', 'general-move': 'Solo move',
};
const VIEWS = ['overview', 'details'];
const OVERVIEW_CHIPS = 3;
const compact = new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 });
const amount = value => value == null ? '—' : compact.format(value).toLowerCase();

// Kills and razes: our own marks. Dealt, taken and lost wait on Task #1991's
// record fields and show a dash until then; value is the selection's cost.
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

export const selectionView = () => view;

export function setSelectionView(next) {
  if (!VIEWS.includes(next) || next === view) return;
  view = next;
  if (model) remembered.set(model.type, view);
  paint();
}

function chipsFor(card, scene) {
  const chips = [];
  const order = ORDERS[scene.dataset.orderMode] ?? (card.count === 1 ? card.task : '');
  if (order) chips.push({ label: order, current: true });
  // The stance is '' when the selection mixes stances or holds no fighter.
  const stance = scene.dataset.selectedStance ? STANCES[Number(scene.dataset.selectedStance)] : '';
  if (stance) chips.push({ label: stance });
  const idle = Number(document.getElementById('idle-villager-count')?.textContent || 0)
    + Number(document.getElementById('idle-military-count')?.textContent || 0);
  if (idle > 0) chips.push({ label: idle + ' idle', warn: true });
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
    node.className = 'chip' + (chip.current ? ' ord' : '') + (chip.warn ? ' warn' : '');
    node.textContent = chip.label;
    return node;
  }));
}

function paintRecord() {
  const host = document.getElementById('selection-record');
  if (!host || !model) return;
  const cells = RECORD.map(([key, label, icon, detail]) => {
    const value = key === 'value' ? model.value : key === 'kills' ? totals?.kills : key === 'razes' ? totals?.razes : null;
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
  selection()?.setAttribute('data-view', view);
}

function paint() {
  if (!model) return;
  if (model.type !== kind) {
    kind = model.type;
    view = remembered.get(kind) ?? 'overview';
    chipKey = recordKey = '';
  }
  paintTabs();
  paintChips(chipsFor(model.card, model.scene));
  paintRecord();
}

// Called from buildings.js after the card is drawn. `card` is describeSelection's
// result; `value` is the cost of the owned selected actors.
export function paintSelectionShell(card, scene, value) {
  model = { card, scene, value, type: card.type ?? '' };
  paint();
}

export function clearSelectionShell() {
  model = null;
  chipKey = recordKey = '';
  document.getElementById('selection-chips')?.replaceChildren();
  const record = document.getElementById('selection-record');
  if (record) record.innerHTML = '';
}

export function initSelectionShell() {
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
  for (const id of ['idle-villager-count', 'idle-military-count']) {
    const node = document.getElementById(id);
    if (node) new MutationObserver(() => paint()).observe(node, { childList: true, characterData: true, subtree: true });
  }
  onRecordTotals(next => {
    totals = next;
    paintRecord();
  });
}
