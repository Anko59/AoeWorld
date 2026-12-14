import { artReady, entityIcon, icon } from '/interface/ui-art.js';
import { autoFit } from '/interface/selection-grid.js';
import { buildingKind, names, techArt, techTitle, unitKind } from './catalog.js';
import { byId, escapeMarkup, renderFields, show } from './render.js';

export function shelterRows(send) {
  const occupants = byId('garrison-units');
  autoFit(occupants, 36);
  occupants.addEventListener('click', event => {
    const unit = event.target.closest('button[data-unit-id]');
    if (unit) send(15, 4, Number(unit.dataset.unitId));
  });
  let state = {}, previous = '';
  window.aoeGarrison = {
    update(values) {
      const [capacity, enter, bell, backToWork] = values;
      const count = Math.max(0, (values.length - 4) / 4);
      state = { capacity, enter: enter === 1, bell: bell === 1, backToWork: backToWork === 1, count };
      renderFields({ 'garrison-panel': { hidden: !capacity }, 'garrison-count': { textContent: `${count} / ${capacity}` } });
      const signature = values.slice(4).join(',');
      if (signature === previous) return;
      previous = signature;
      let markup = '';
      for (let at = 4; at < values.length; at += 4) {
        const [id, unit, hp, maxHp] = values.slice(at, at + 4);
        const kind = unitKind(unit), label = escapeMarkup(`Ungarrison ${names[kind] ?? "unit"} · ${hp} / ${maxHp} HP`);
        markup += `<button type="button" data-unit-id="${id}" title="${label}" aria-label="${label}">${entityIcon(kind)}</button>`;
      }
      renderFields({ 'garrison-units': { innerHTML: markup } });
    },
  };
  return () => state;
}

function entryName(kind) {
  return kind < 0 ? techTitle(-kind - 1) : names[unitKind(kind)] ?? "Civilisation unit";
}

function queueIcon([low, high, kind], building, progressId) {
  const name = escapeMarkup(entryName(kind));
  const art = kind < 0 ? icon('technologies', techArt(-kind - 1), 'technology') : entityIcon(unitKind(kind));
  const progress = progressId ? `<progress id="${progressId}" max="100" value="0" aria-label="${name} progress"></progress>` : '';
  return `<span class="production-slot"><button type="button" class="unit-token" data-production="${low},${high},${building}"
    title="Cancel ${name}${kind >= 0 ? ' · Shift-click cancels up to five waiting units of this type' : ''}"
    aria-label="Cancel ${name}">${art}</button>${progress}</span>`;
}

const clock = seconds => {
  const whole = Math.max(0, Math.round(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
};

const percentDone = queue =>Math.floor((queue?.elapsed ?? 0) / Math.max(1, queue?.total ?? 0) * 100);

function productionFields(state, card, queue) {
  const { progress, waiting, food, hp, maxHp, market, reseed } = state;
  const complete = progress >= 1000;
  const head = queue?.entries[0];
  const name = head && entryName(head[2]);
  const percent = percentDone(queue);
  // Entries carry their full duration in seconds (wire: hud.js); the head's left time is its share not yet done.
  const queueLength = queue?.entries.reduce((sum, entry) => sum + (entry[3] ?? 0), 0) ?? 0;
  const headLeft = head ? (head[3] ?? 0) * (1 - Math.min(1, (queue.elapsed ?? 0) / Math.max(1, queue.total ?? 0))) : 0;
  const task = head && (head[2] < 0 ? 'Researching ' : 'Training ') + name;
  card.task = !complete ? 'Under construction' : waiting && head ? 'Waiting for housing' : task || 'Ready';
  if (card.owned) {
    if (!complete) card.hint = 'Right-click this foundation with villagers to resume construction';
    if (card.kind === 'Farm') card.hint = 'Right-click this Farm with a villager to work it';
  }
  return {
    'building-hp': { textContent: `${hp} / ${maxHp} HP` },
    'building-status': { textContent: !complete ? `Constructing · ${Math.floor(progress / 10)}%` :
      food >= 0 ? `Complete · ${food} food remaining` : 'Complete' },
    'construction-progress': { hidden: complete, value: progress },
    'market-prices': { textContent: card.owned && market ?
      `Prices per 100: wood ${market[0]} · food ${market[1]} · stone ${market[2]} gold` : '' },
    'farm-reseed-queue': { hidden: !card.owned || !reseed },
    'farm-reseed-count': { textContent: reseed?.count },
    'production-label': { textContent: head ? `${waiting ? 'Waiting for housing · ' + name : task} · ${clock(headLeft)} left` : '' },
    'production-length': { textContent: head ? `Queue ${clock(queueLength)}` : '' },
    ...(head ? { 'production-progress': { value: percent, 'aria-label': task + ' progress' } } : {}),
  };
}

function pageCapacity(host) {
  const layout = getComputedStyle(host);
  const columns = layout.gridTemplateColumns.split(' ').length;
  const row = parseFloat(layout.gridAutoRows), gap = parseFloat(layout.rowGap);
  const rows = Math.floor((host.clientHeight + gap) / (row + gap));
  return Math.max(1, rows * columns);
}

export function productionRows(send) {
  const list = byId('training-multi');
  const [host, pager] = list.children;
  const queue = byId('production-queue');
  autoFit(queue, 48);
  const cancel = event => {
    const button = event.target.closest('button[data-production]');
    if (!button) return;
    const [low, high, building] = button.dataset.production.split(',').map(Number);
    send(25, low, building, high, Number(event.shiftKey));
  };
  queue.addEventListener('click', cancel);
  host.addEventListener('click', cancel);
  let page = 0, pageSize = 1, queueKey = '', groupsKey = '', groups = [];
  artReady.then(() => { queueKey = ''; groupsKey = ''; });
  const visibleGroups = () => groups.slice(page * pageSize, (page + 1) * pageSize);
  const pageCount = () => Math.ceil(groups.length / pageSize);
  function groupProgress() {
    for (const group of visibleGroups()) {
      if (group.entries.length) renderFields({ ['production-progress-' + group.id]: { value: percentDone(group) } });
    }
  }
  function drawGroups() {
    const pages = pageCount();
    page = Math.min(page, Math.max(0, pages - 1));
    pager.hidden = pages <= 1;
    pager.textContent = `${page + 1} / ${pages} ›`;
    host.innerHTML = visibleGroups().map(({ id, kind, entries }, i) => {
      const site = escapeMarkup(names[buildingKind(kind)] ?? "Civilisation building");
      return `<div class="training-row">
        <span class="training-site" title="${site} · ${id}">${site} ${page * pageSize + i + 1}</span>
        <span class="training-tokens">${entries.map((entry, index) => queueIcon(entry, id, index === 0 ? "production-progress-" + id : "")).join('') || 'Empty'}</span>
      </div>`;
    }).join('');
    groupProgress();
  }
  new ResizeObserver(() => {
    if (!host.clientWidth || !host.clientHeight) return;
    const capacity = pageCapacity(host);
    if (capacity === pageSize) return;
    page = Math.floor(page * pageSize / capacity);
    pageSize = capacity;
    drawGroups();
  }).observe(host);
  pager.addEventListener('click', () => {
    if (pageCount() <= 1) return;
    page = (page + 1) % pageCount();
    drawGroups();
  });
  return (state, card, { queue: production, trainingRows }) => {
    const building = state.kind >= 0 && card.building;
    const single = building && card.count === 1;
    const activeQueue = single && card.owned ? production : null;
    show('building-panel', single);
    show('production', Boolean(activeQueue?.entries.length));
    const entries = activeQueue?.entries ?? [], key = JSON.stringify([activeQueue?.id, entries]);
    if (queueKey !== key) {
      queueKey = key;
      queue.innerHTML = entries.map((entry, i) => queueIcon(entry, activeQueue.id, i === 0 ? "production-progress" : "")).join('');
    }
    if (single) renderFields(productionFields(state, card, activeQueue));
    groups = building && card.owned && card.count > 1 ? trainingRows : [];
    show('training-multi', groups.length > 0);
    const groupKey = JSON.stringify(groups.map(({ id, kind, entries }) => [id, kind, entries]));
    if (groupsKey !== groupKey) {
      groupsKey = groupKey;
      drawGroups();
    } else {
      groupProgress();
    }
  };
}
