import { artReady, entityIcon, icon } from '/interface/ui-art.js';
import { autoFit } from '/interface/selection-grid.js';
import { buildingKind, names, techArt, techTitle, unitKind } from './catalog.js';
import { byId, escapeMarkup, renderFields, show } from './render.js';
import { batchesOf, clock, timelineMarkup } from '../selection/queue.js';
import { buildingsOverview } from '../selection/buildings-overview.js';
import { cancelled } from '../sound/events.js';

export function shelterRows(send) {
  const occupants = byId('garrison-units');
  autoFit(occupants, 36);
  occupants.addEventListener('click', event => {
    const unit = event.target.closest('button[data-unit-id]');
    if (unit) send(15, 4, Number(unit.dataset.unitId));
  });
  let state = {}, previous = '';
  window.aoeGarrison = {
    update(values, exile = -1) {
      const [capacity, enter, bell, backToWork] = values;
      const count = Math.max(0, (values.length - 4) / 4);
      const inside = Array.from({ length: count }, (_, i) => values[5 + 4 * i]);
      const royal = inside.findIndex(code => unitKind(code) === 'King');
      const king = royal < 0 ? null : values[4 + 4 * royal];
      state = { capacity, king, exile, enter: enter === 1, bell: bell === 1, backToWork: backToWork === 1, count, inside };
      renderFields({ 'garrison-panel': { hidden: !capacity }, 'garrison-count': { textContent: `${count} / ${capacity}` } });
      const signature = values.slice(4).join(',');
      if (signature === previous) return;
      previous = signature;
      let markup = '';
      for (let at = 4; at < values.length; at += 4) {
        const [id, unit, hp, maxHp] = values.slice(at, at + 4);
        const kind = unitKind(unit);
        const action = kind === 'King' ? 'Move King · leave the capital' : 'Ungarrison ' + (names[kind] ?? 'unit');
        const label = escapeMarkup(`${action} · ${hp} / ${maxHp} HP`);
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

const artOf = kind => kind < 0 ? icon('technologies', techArt(-kind - 1), 'technology') : entityIcon(unitKind(kind));

// `batch` is the number of queued units in this unit's batch, shown on the batch's first icon.
function queueIcon([low, high, kind], building, progressId, batch = 0) {
  const name = escapeMarkup(entryName(kind));
  const progress = progressId ? `<progress id="${progressId}" max="100" value="0" aria-label="${name} progress"></progress>` : '';
  const count = batch > 1 ? `<b class="batch-count">×${batch}</b>` : '';
  return `<span class="production-slot"><button type="button" class="unit-token" data-production="${low},${high},${building}"
    title="Cancel ${name}${kind >= 0 ? ' · Shift-click cancels up to five waiting units of this type' : ''}"
    aria-label="Cancel ${name}">${artOf(kind)}${count}</button>${progress}</span>`;
}

const percentDone = queue => Math.floor((queue?.elapsed ?? 0) / Math.max(1, queue?.total ?? 0) * 100);

// Each entry's seconds (wire: hud.js); the head only has its share not yet done.
function queueUnits(queue) {
  const done = Math.min(1, (queue?.elapsed ?? 0) / Math.max(1, queue?.total ?? 0));
  return (queue?.entries ?? []).map(([low, high, kind, seconds = 0], index) => ({
    low, high, kind, seconds: index === 0 ? seconds * (1 - done) : seconds,
  }));
}

function productionFields(state, card, queue) {
  const { progress, waiting, food, hp, maxHp, market, reseed } = state;
  const complete = progress >= 1000;
  const head = queue?.entries[0];
  const name = head && entryName(head[2]);
  const percent = percentDone(queue);
  const units = queueUnits(queue);
  const headLeft = units[0]?.seconds ?? 0;
  const queueEnd = units.reduce((sum, unit) => sum + unit.seconds, 0);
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
    'production-label': { textContent: head ? `${waiting ? 'Waiting for housing · ' + name : task} · ${percent}%` : '' },
    'current-progress': { value: percent },
    'production-left': { textContent: head ? `${clock(headLeft)} left` : '' },
    'production-length': { textContent: head ? `queue ends ${clock(queueEnd)}` : '' },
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

export function productionRows(order) {
  const send = (action, ...values) => {
    if (action === 25) cancelled(values[0], values[2], values[3]);
    order(action, ...values);
  };
  const overview = buildingsOverview();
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
  // Details: right-click a batch cancels its first unit, as a click on its Overview icon does.
  const timeline = byId('production-timeline');
  timeline.addEventListener('contextmenu', event => {
    const run = event.target.closest('button[data-production]');
    if (!run) return;
    event.preventDefault();
    const [low, high, building] = run.dataset.production.split(',').map(Number);
    send(25, low, building, high, 0);
  });
  // Wheel on a run: up trains one more of its unit, down cancels its last unit.
  timeline.addEventListener('wheel', event => {
    const run = event.target.closest('button[data-production]');
    if (!run || !event.deltaY) return;
    event.preventDefault();
    const building = Number(run.dataset.production.split(',')[2]);
    const kind = Number(run.dataset.kind);
    if (event.deltaY < 0) {
      if (kind >= 0) send(1, kind, 0, 1);
    } else {
      const [low, high] = run.dataset.last.split(',').map(Number);
      send(25, low, building, high, 0);
    }
  }, { passive: false });
  let page = 0, pageSize = 1, queueKey = '', timelineKey = '', groupsKey = '', groups = [];
  artReady.then(() => { queueKey = ''; groupsKey = ''; timelineKey = ''; });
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
    const activeQueue = single && card.owned && production?.id === card.first?.id ? production : null;
    show('building-panel', single);
    show('production', Boolean(activeQueue?.entries.length));
    const entries = activeQueue?.entries ?? [], key = JSON.stringify([activeQueue?.id, entries]);
    // The timeline's head moves on with time, so it is rebuilt every five seconds rather than every tick.
    const units = activeQueue ? queueUnits(activeQueue) : [];
    const timeKey = key + Math.round((units[0]?.seconds ?? 0) / 5);
    if (queueKey !== key) {
      queueKey = key;
      const batches = new Map(batchesOf(units).map(batch => [batch.first, batch.count]));
      queue.innerHTML = entries.map((entry, i) => queueIcon(entry, activeQueue.id, i === 0 ? "production-progress" : "", batches.get(i))).join('');
    }
    if (timeKey !== timelineKey) {
      timelineKey = timeKey;
      timeline.innerHTML = entries.length ? timelineMarkup(batchesOf(units), units.reduce((sum, unit) => sum + unit.seconds, 0), {
        art: artOf, name: entryName, building: activeQueue.id,
      }) : '';
    }
    if (single) renderFields(productionFields(state, card, activeQueue));
    groups = building && card.owned && card.count > 1 ? trainingRows : [];
    // Overview groups the same queues by building type; Details keeps one
    // row per building in #training-multi (the production board comes later).
    overview(groups);
    const groupKey = JSON.stringify(groups.map(({ id, kind, entries }) => [id, kind, entries]));
    if (groupsKey !== groupKey) {
      groupsKey = groupKey;
      drawGroups();
    } else {
      groupProgress();
    }
  };
}
