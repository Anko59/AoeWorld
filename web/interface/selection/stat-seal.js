import { entityIcon, icon } from '../ui-art.js';
import { names } from '../menu/catalog.js';
import { escapeMarkup } from '../selection-grid.js';
import { clock } from './queue.js';
import { onRecordTotals } from '/interface/combat-statistics.js';

// The single-unit stat seal (#1993): a hexagon radar in both tabs of
// the selection centre. Six axes, labelled at their vertices with the DE
// staticons and the current (researched) values the HUD already sends.
// Job-specific work rate is unavailable and has no plotted magnitude.

const CENTRE = 78, RADIUS = 48, LABEL_RADIUS = 63;
const VETERAN_KILLS = 5;

// Fixed per-axis ceilings, approximating the strongest trainable unit of the
// age (a fully upgraded Paladin or Imperial unique): a value at the ceiling
// reaches the outer ring and anything above it clamps there.
export const SEAL_MAXIMA = {
  attack: 25, melee: 12, pierce: 12, range: 12, speed: 2, hp: 300, workrate: 1,
};

export function axisFraction(key, value) {
  const max = SEAL_MAXIMA[key];
  if (!max || value == null || !Number.isFinite(value)) return null;
  return Math.min(1, Math.max(0, value / max));
}

// Axes clockwise from the top: attack, melee armour, pierce armour, range,
// speed, and hit points — or the work rate for an owned villager, whose sixth axis
// is the rate at the job it holds rather than its health.
export function sealAxes(actor) {
  const sixth = actor.owned !== false && actor.kind === 'Villager'
    ? { key: 'workrate', label: 'work rate', icon: 'workrate', value: null }
    : { key: 'hp', label: 'hit points', icon: 'hp', value: actor.maxHp };
  return [
    { key: 'attack', label: 'attack', icon: 'damage', value: actor.attack },
    { key: 'melee', label: 'melee armour', icon: 'armor', value: actor.melee },
    { key: 'pierce', label: 'pierce armour', icon: 'range-armor', value: actor.pierce },
    { key: 'range', label: 'range', icon: 'range', value: actor.range },
    { key: 'speed', label: 'base speed', icon: 'movementSpeed', value: actor.speed ?? null },
    sixth,
  ];
}

const angle = index => (-90 + 60 * index) * Math.PI / 180;
const point = (index, fraction) => [
  CENTRE + RADIUS * fraction * Math.cos(angle(index)),
  CENTRE + RADIUS * fraction * Math.sin(angle(index)),
];
const ring = fraction => Array.from({ length: 6 }, (_, i) => point(i, fraction).join(',')).join(' ');
const format = axis => {
  if (axis.value == null) return '–';
  if (axis.key === 'speed' || axis.key === 'workrate') return String(Math.round(axis.value * 100) / 100);
  return String(Math.round(axis.value));
};

function note(actor) {
  if (actor.kind === 'Villager' && actor.amount > 0) {
    const percent = Math.min(100, Math.round(100 * actor.amount / Math.max(1, actor.capacity)));
    const words = `${actor.amount} of ${actor.capacity} ${actor.resource} in the basket`;
    return `<p class="seal-basket" title="${words}" aria-label="${words}">${icon('resources', actor.resource, actor.resource)}<b>${actor.amount}/${actor.capacity}</b><span class="seal-bar" aria-hidden="true"><i style="width:${percent}%"></i></span></p>`;
  }
  return record?.kills >= VETERAN_KILLS ? '<p class="seal-veteran"><span aria-hidden="true">★</span> Veteran</p>' : '';
}

function render(actor) {
  const axes = sealAxes(actor);
  const fill = axes.map((axis, i) => point(i, axisFraction(axis.key, axis.value) ?? 0).join(',')).join(' ');
  const lines = axes.map((_, i) => {
    const [x, y] = point(i, 1);
    return `<line class="seal-axis" x1="${CENTRE}" y1="${CENTRE}" x2="${x}" y2="${y}"/>`;
  }).join('');
  const vertices = axes.map((axis, i) => {
    const x = (CENTRE + LABEL_RADIUS * Math.cos(angle(i))) / 156 * 100;
    const y = (CENTRE + LABEL_RADIUS * Math.sin(angle(i))) / 156 * 100;
    return `<span class="seal-vertex" data-stat="${axis.key}" title="${axis.label}" style="left:${x}%;top:${y}%"><i class="stat-icon" style="--stat:var(--ui-stat-${axis.icon})" aria-hidden="true"></i><b>${format(axis)}</b></span>`;
  }).join('');
  const summary = axes.map(axis => `${axis.label} ${format(axis)}`).join(', ');
  return `<div class="seal-wrap" role="img" aria-label="Unit statistics: ${summary}">`
    + `<svg class="seal-svg" viewBox="0 0 156 156" aria-hidden="true">`
    + `<polygon class="seal-ring" points="${ring(1)}"/><polygon class="seal-ring inner" points="${ring(2 / 3)}"/><polygon class="seal-ring inner" points="${ring(1 / 3)}"/>`
    + lines + `<polygon class="seal-fill" points="${fill}"/></svg>${vertices}</div>${note(actor)}`;
}

// The hover slip of an army stack draws the same seal for one sample unit.
export { render as renderSeal };

const host = () => document.getElementById('stat-seal');
let card = null, record, price, sheetActor, painted = '', sheet = '';

const targets = ['cavalry', 'archers', 'infantry', 'spears', 'rams', 'buildings', 'monks'];
function details(actor) {
  const { attack, baseAttack, reload, bonuses = [], melee, pierce, speed, sight } = actor;
  const bonus = Math.max(0, ...bonuses);
  const delta = attack - baseAttack;
  const breakdown = delta ? ` (${baseAttack}${delta > 0 ? '+' : ''}${delta})` : '';
  const row = (label, value, icon) =>
    `<div><i class="stat-icon" style="--stat:var(--ui-stat-${icon})"></i>${label}<b>${value}</b></div>`;
  const victims = Object.entries(record?.victims ?? {}).sort((a,b) => b[1] - a[1]);
  const portraits = victims.map(([kind, count]) =>
    `<span title="${escapeMarkup(names[kind] ?? kind)}">${entityIcon(kind)}×${count}</span>`).join('');
  const cost = price?.map((n, i) => n ? n + ['F','W','G','S'][i] : '').filter(Boolean).join(' ');
  const alive = record && actor.tickHz ? ' · ' + clock(record.alive / actor.tickHz) : '';
  return `<section><strong>Offence</strong>
    ${row('Attack', attack + breakdown, 'damage')}
    ${row('Reload', reload ? reload + 's' : '–', 'reloadTime')}
    ${row(bonus ? 'vs ' + targets[bonuses.indexOf(bonus)] : 'Class bonus', '+' + bonus, 'damage')}
    ${row('Damage/s', reload ? +(attack / reload).toFixed(1) : 0, 'damage')}</section>
    <section><strong>Defence &amp; move</strong>
    ${row('HP', actor.hp + '/' + actor.maxHp, 'hp')}
    ${row('Armour', melee + '/' + pierce, 'armor')}
    ${row('Speed', +(speed ?? 0).toFixed(2), 'movementSpeed')}
    ${row('Sight', sight, 'range')}</section>
    <section><strong>Record${alive}</strong>
    <div class="victims">${portraits || (record ? record.kills + ' kills' : '')}</div>
    ${row('Dealt', record?.dealt ?? '–', 'damage')}
    ${row('Taken', record?.taken ?? '–', 'hp')}
    ${price == null ? '' : row('Cost', cost || '0', 'gold')}</section>`;
}

// The seal reads one actor: a single owned unit, or a single visible enemy
// unit or building (the 'enemy' card), whose attack, armour, HP and range the
// HUD already sends for every visible actor.
export function sealSubject(next) {
  if (next?.count !== 1) return null;
  return next.type === 'unit' || next.type === 'enemy' ? next.first : null;
}

function paint() {
  const node = host();
  if (!node) return;
  const actor = sealSubject(card);
  const stats = document.getElementById('selection-stats');
  if (!actor) {
    if (sheet) stats.replaceChildren();
    sheet = '';
    node.hidden = true;
    node.replaceChildren();
    painted = '';
    return;
  }
  const html = render(actor);
  const next = details(actor);
  if (next !== sheet) {
    // The alive clock refreshes the sheet while a long record is being read.
    const scroll = actor.id === sheetActor && stats.querySelector('.victims')?.scrollTop;
    sheetActor = actor.id;
    sheet = next;
    stats.innerHTML = next;
    if (scroll) stats.querySelector('.victims').scrollTop = scroll;
  }
  if (html === painted && !node.hidden) return;
  painted = html;
  node.innerHTML = html;
  node.hidden = false;
}

// Called from buildings.js after the card is drawn, beside the selection shell.
export function paintStatSeal(next, cost) {
  price = cost;
  card = next;
  paint();
}

// The Veteran note reads the selected unit's kill total, the same record the
// shell's identity column shows.
onRecordTotals(totals => {
  record = totals;
  if (card) paint();
});
