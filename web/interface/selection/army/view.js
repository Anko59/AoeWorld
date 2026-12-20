// Army stacks (Task #1996): one stack per unit kind (portrait, count, 10-bucket
// health histogram; a work strip for villagers), folding by class past eight
// kinds. Overview shows the stacks; Details adds a stat line per stack, the
// army strength block, folded members and a table view. The whole sheet is one
// string per update, written only when it changed, with no per-unit nodes.
import { escapeMarkup } from '/interface/selection-grid.js';
import { JOBS } from '/interface/selection/jobs.js';
import { BUCKETS, FOLD_THRESHOLD, analyse, foldClasses, healthPercent, strength } from './model.js';
import { bindSlip } from './slip.js';

const compact = new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 });
export const short = value => value == null || !Number.isFinite(value) ? '—' : compact.format(value).toLowerCase();
const stat = (name, label) => `<i class="stat-icon" style="--stat:var(--ui-stat-${name})" title="${label}" aria-hidden="true"></i>`;
const MEMBER_PORTRAITS = 4;

const barColour = bucket => `hsl(${Math.round(bucket / (BUCKETS - 1) * 120)} 70% 45%)`;
export function histogram(hist) {
  const peak = Math.max(1, ...hist);
  return `<span class="stack-histogram" aria-hidden="true">${hist.map((count, bucket) =>
    `<i class="stack-bar" data-bucket="${bucket}" data-count="${count}" style="--h:${Math.round(count / peak * 100)}%;--c:${barColour(bucket)}"></i>`).join('')}</span>`;
}
// Villagers show what they do instead of how hurt they are: one segment per
// job in the job's colour, idle last.
function workStrip(jobs, count) {
  return `<span class="stack-work" aria-hidden="true">${JOBS.map((job, index) => jobs[index]
    ? `<i data-job="${job.key}" data-count="${jobs[index]}" style="flex:${jobs[index]};--c:${job.colour}"></i>` : '').join('')}</span>`;
}
const gauge = stack => stack.kind === 'Villager' || stack.label === 'Villagers'
  ? workStrip(stack.jobs, stack.count) : histogram(stack.hist);

// Two key stats per stack, for the Details board.
function statLine(stack) {
  const average = value => Math.round(value / stack.count);
  if (stack.kind === 'Villager') {
    return `<span class="stack-stats">${stat('hp', 'basket')}${stack.capacity ? Math.round(100 * stack.carried / stack.capacity) + '%' : '—'}`
      + `<span class="stat-gap"></span>${stat('workrate', 'idle')}${stack.idle}</span>`;
  }
  if (stack.members) {
    return `<span class="stack-stats">${stat('hp', 'health left')}${healthPercent(stack)}%<span class="stat-gap"></span>${stat('workrate', 'idle')}${stack.idle}</span>`;
  }
  return `<span class="stack-stats">${stat('damage', 'attack')}${average(stack.attack)}`
    + `<span class="stat-gap"></span>${stat('armor', 'melee and pierce armour')}${average(stack.melee)}/${average(stack.pierce)}</span>`;
}

function kindButton(stack, art) {
  const name = escapeMarkup(stack.name);
  return `<button type="button" class="army-stack" data-stack-kind="${escapeMarkup(stack.kind)}" data-unit-id="${stack.firstId}" data-count="${stack.count}" aria-label="${name} ${stack.count}"><span class="stack-portrait">${art(stack)}<b class="stack-count" aria-hidden="true">${stack.count}</b></span>${gauge(stack)}<span class="stack-label">${name}</span>${statLine(stack)}</button>`;
}

function classButton(group, expanded, art) {
  const label = escapeMarkup(group.label), types = group.members.length;
  const members = group.members.slice(0, MEMBER_PORTRAITS).map(member => `<span class="member-portrait">${art(member)}</span>`).join('');
  return `<button type="button" class="army-stack army-class" data-class="${label}" data-count="${group.count}" aria-expanded="${expanded}" aria-label="${label} ${group.count}"><span class="stack-portrait">${art(group)}<b class="stack-count" aria-hidden="true">${group.count}</b></span>${gauge(group)}<span class="stack-label">${label}</span>${statLine(group)}<span class="stack-members">${members}</span><span class="stack-types">${types} ${types === 1 ? 'type' : 'types'} ${expanded ? '▾' : '▸'}</span></button>`;
}

function strengthBlock(total) {
  return `<aside class="army-strength" aria-label="Army strength"><h3>Strength</h3>`
    + `<p>${stat('hp', 'health left')}<span>Health left</span><b>${total.healthLeft}%</b></p>`
    + `<span class="strength-bar"><i style="width:${total.healthLeft}%"></i></span>`
    + `<p>${stat('damage', 'damage per second')}<span>Damage / s</span><b>${short(total.dps)}</b></p>`
    + `<p>${stat('hp', 'hurt')}<span>Hurt</span><b>${total.hurt}</b></p>`
    + `<p>${stat('workrate', 'idle')}<span>Idle</span><b>${total.idle}</b></p></aside>`;
}

const HEAD = [['Type', ''], ['Units', 'num'], ['Health', ''], ['Atk', 'num'], ['Armour', 'num'], ['Kills', 'num'],
  ['Razes', 'num'], ['Dealt', 'num'], ['Taken', 'num'], ['Lost', 'num'], ['Value', 'num'], ['Idle', 'num']];
function table(stacks, art, ctx) {
  const rows = stacks.map(stack => {
    const record = ctx.record?.get(stack.kind), cost = ctx.cost?.(stack.kind);
    const average = value => Math.round(value / stack.count);
    return `<tr data-stack-kind="${escapeMarkup(stack.kind)}"><th scope="row"><span class="row-portrait">${art(stack)}</span>${escapeMarkup(stack.name)}</th>`
      + `<td class="num">${stack.count}</td><td>${histogram(stack.hist)}</td><td class="num">${average(stack.attack)}</td>`
      + `<td class="num">${average(stack.melee)}/${average(stack.pierce)}</td><td class="num">${short(record?.kills)}</td>`
      + `<td class="num">${short(record?.razes)}</td><td class="num">${short(record?.dealt)}</td><td class="num">${short(record?.taken)}</td>`
      + `<td class="num">—</td><td class="num">${cost == null ? '—' : short(cost * stack.count)}</td><td class="num">${stack.idle}</td></tr>`;
  }).join('');
  return `<table class="army-table"><thead><tr>${HEAD.map(([name, kind]) => `<th scope="col" class="${kind}">${name}</th>`).join('')}</tr></thead><tbody>${rows}</tbody></table>`;
}

const states = new WeakMap();

// units: the selected actors; ctx: { icon(kind, tint), tintOf(actor), cost(kind) }.
export function renderArmy(container, units, ctx) {
  const state = states.get(container) ?? bindState(container);
  state.ctx = ctx;
  container.hidden = units.length === 0;
  if (!units.length) {
    if (state.html) { state.html = ''; state.stacks = []; container.replaceChildren(); }
    return;
  }
  state.stacks = analyse(units, ctx.tintOf);
  // Unfolding resets when the set of kinds changes, so a stale class never opens.
  const kinds = state.stacks.map(stack => stack.kind).sort().join(',');
  if (kinds !== state.kinds) { state.kinds = kinds; state.unfolded.clear(); }
  paint(container, state);
}

function paint(container, state) {
  const { stacks, ctx } = state;
  const icons = new Map();
  const art = stack => {
    const key = stack.kind + '|' + stack.tint;
    if (!icons.has(key)) icons.set(key, ctx.icon(stack.kind, stack.tint));
    return icons.get(key);
  };
  const folded = stacks.length > FOLD_THRESHOLD;
  const html = [];
  const byKey = new Map();
  if (!folded) {
    for (const stack of stacks) { byKey.set(stack.kind, stack); html.push(kindButton(stack, art)); }
  } else {
    for (const group of foldClasses(stacks)) {
      const open = state.unfolded.has(group.label);
      byKey.set('class:' + group.label, group);
      html.push(classButton(group, open, art));
      if (open) {
        html.push('<span class="army-members">');
        for (const member of group.members) { byKey.set(member.kind, member); html.push(kindButton(member, art)); }
        html.push('</span>');
      }
    }
  }
  const markup = `<div class="army-board">${html.join('')}${strengthBlock(strength(stacks))}</div>${container.dataset.mode === 'table' ? table(stacks, art, { ...ctx, record: state.record }) : ''}`;
  state.byKey = byKey;
  if (markup === state.html) return;
  state.html = markup;
  container.innerHTML = markup;
  state.slip?.refresh();
}

function bindState(container) {
  const state = { stacks: [], byKey: new Map(), unfolded: new Set(), kinds: '', html: '', ctx: null, record: null, slip: null, send: null };
  states.set(container, state);
  state.slip = bindSlip(container, () => state.byKey);
  container.addEventListener('click', event => {
    const stack = event.target.closest('.army-stack');
    if (!stack) return;
    if (stack.classList.contains('army-class')) {
      const label = stack.dataset.class;
      if (!state.unfolded.delete(label)) state.unfolded.add(label);
      paint(container, state);
      return;
    }
    const free = event.altKey ? window.aoeNavigation?.freeGroup?.() ?? -1 : -1;
    // Action 16 bits: 1 Shift (remove), 2 by kind, 4 only the hurt of that kind,
    // and 1 + control-group digit above bit 3 to store the result (Alt).
    const code = event.ctrlKey ? 4 : event.altKey ? 2 | (free >= 0 ? (free + 1) << 3 : 0) : Number(event.shiftKey) + 2;
    state.send?.(16, code, Number(stack.dataset.unitId));
  });
  return state;
}

// The click sender and the per-kind record arrive after the DOM is bound.
export function bindArmy(container, send) {
  (states.get(container) ?? bindState(container)).send = send;
  // The board | table switch of Details sits left of the tabs.
  const tabs = document.getElementById('selection-tabs');
  if (!tabs || document.getElementById('army-mode')) return;
  const mode = document.createElement('div');
  mode.id = 'army-mode';
  mode.setAttribute('role', 'group');
  mode.setAttribute('aria-label', 'Details layout');
  mode.innerHTML = '<button type="button" data-mode="board" aria-pressed="true" aria-label="Board view" title="Board view">▦</button>'
    + '<button type="button" data-mode="table" aria-pressed="false" aria-label="Table view" title="Table view">☰</button>';
  mode.addEventListener('click', event => {
    const button = event.target.closest('button');
    if (!button) return;
    container.dataset.mode = button.dataset.mode;
    const state = states.get(container);
    if (state?.stacks.length) { state.html = ''; paint(container, state); }
    for (const other of mode.children) other.setAttribute('aria-pressed', String(other === button));
  });
  tabs.before(mode);
}

// Combat record totals with the per-kind rows (kills, razes, dealt, taken) from combat-statistics.
export function armyRecord(container, totals) {
  const state = states.get(container);
  if (!state) return;
  state.record = totals?.byKind ?? null;
  state.slip?.record(totals);
  if (state.stacks.length) paint(container, state);
}
