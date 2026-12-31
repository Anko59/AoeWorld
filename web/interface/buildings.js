import { cancelled } from './sound/events.js';
import { updateButtonTooltip } from '/interface/controls/tooltip.js';
import { set, attribute } from '/interface/dom/update.js';
import { transportLoads } from '/interface/navy/indicators.js';
import { artReady } from '/interface/ui-art.js';
import { combatStatistics } from '/interface/combat-statistics.js';
import { buildingCodes, buildingKinds, installNative, listTechs, names, techCodes, unitKind } from './menu/catalog.js';
import { camp as warCamp, onCamps } from './menu/camp.js';
import { describeCommands } from './menu/commands.js';
import { onRoleChange, roleCommands, roleSignature } from './menu/roles.js';
import { selectionCentre } from './selection/centre.js';
import { byId, commandGrid, renderFields, show, text } from './menu/render.js';
import { shelterRows } from './menu/production.js';

const buildCount = buildingCodes;
const buildStart = 6 + techCodes, foundationCount = buildStart + buildCount;
const ageNames = ['Dark', 'Feudal', 'Castle', 'Imperial'];

function readCatalog(values, research) {
  let at = 0;
  const next = size => {
    const row = Array.from(values.subarray(at, at + size));
    at += size;
    return row;
  };
  const buildings = [], units = [], unitRules = {};
  const [sites] = next(1);
  for (let i = 0; i < sites; i++) {
    const [code, cell, age, buildable, required, population, dropOff] = next(7);
    const cost = next(4), [attack, minRange, range, damage] = next(4);
    buildings[code] = { cell, age, buildable: buildable === 1, requires: required < 0 ? undefined : required,
      population, dropOff, cost, attack, minRange, range, damage };
  }
  const [count] = next(1);
  for (let i = 0; i < count; i++) {
    const [code, formation, stance, ...cost] = next(8), eats = cost.pop();
    units[code] = { formation: formation === 1, stance: stance === 1, cost, eats };
    unitRules[unitKind(code)] = units[code];
  }
  // `techs` is by code, as research availability and queues name them.
  const list = listTechs(research), techs = [];
  for (const tech of list) techs[tech.index] = tech;
  return { buildings, list, techs, units, unitRules };
}

function readBuildingState(v, tower) {
  const [age, kind, hp, maxHp, progress, food] = v;
  const current = v[foundationCount] ?? 0;
  const from = foundationCount + 1;
  const train = from + current * 3, market = train + 3 * v[train] + 2;
  const reseed = market + 15;
  return {
    age, kind, tower: Array.from(tower), hp, maxHp, progress, food,
    researchAvailability: Array.from(v.subarray(6, buildStart)),
    build: v.subarray(buildStart, foundationCount),
    foundations: v.subarray(from, train),
    training: Array.from(v.subarray(train + 1, market - 1)),
    primary: v[market - 1],
    market: buildingKinds[kind] === 'Market' && progress >= 1000 ? v.subarray(market, reseed) : null,
    reseed: buildingKinds[kind] === 'Mill' ? { count: v[reseed], add: v[reseed + 1] === 1, remove: v[reseed + 2] === 1, cost: v[reseed + 3] } : null,
    scouts: v[reseed + 4], scouting: v[reseed + 5], scoutsDone: v[reseed + 6], scoutsWait: v[reseed + 7],
    transportCapacity: v[reseed + 8],
    cargo: v[reseed + 8] ? v[reseed + 9] : null,
    transport: v.subarray(reseed + 10, -1),
    waiting: v[v.length - 1] === 1,
  };
}

function drawFoundations(positions) {
  let labels = '';
  for (let i = 0; i < positions.length; i += 3) {
    const [x, y, progress] = positions.subarray(i, i + 3);
    const done = Math.abs(progress);
    labels += `<span style="left:${x}px;top:${y}px"${progress < 0 ? ' class="occupation"' : ''}>${progress < 0 ? 'Taking ' : ''}${Math.floor(done / 10)}%<progress max="1000" value="${done}"></progress></span>`;
  }
  renderFields({ 'construction-labels': { innerHTML: labels } });
}

let tooltips = [];

export function initBuildings() {
  const send = (...args) => {
    const [action, low, , high, batch] = args;
    // A batch leaves the unit in training alone.
    if (action === 25 && !batch) cancelled(low, high);
    return window.aoeBuildings?.command?.(...args);
  };
  const shelter = shelterRows(send);
  const drawSelection = selectionCentre(send);
  for (const [code, kind] of ['villagers', 'military'].entries()) {
    byId('idle-' + kind).addEventListener('click', event =>
      send(17, code, event.ctrlKey || event.detail >= 2 ? 1 : 0));
  }
  let page = 'closed', commandPage = 0, formation = 0, selectionKey = '';
  let selection = { selected: [], queue: null, trainingRows: [] }, resource = null;
  let state, rules, previewScene, lastPreview, rendered = '', callback, plan = '', farm = '';
  const dispatch = (order, shift) => {
    if (Array.isArray(order)) {
      const [action, code, lots, target = 0] = order;
      if (action === 5) formation = code;
      callback?.(action, code, target, lots ?? (shift ? 5 : 1));
    } else if (typeof order === 'function') {
      order();
      page = 'closed';
      commandPage = 0;
    } else if (order === 'next' || order === 'previous') {
      commandPage += order === 'next' ? 1 : -1;
    } else {
      if (page !== 'closed') callback?.(11, 0, 0, 1);
      page = order;
      commandPage = 0;
    }
    render();
  };
  const grid = commandGrid(dispatch);
  // A panel may report its role after the card was drawn: only the grid is redrawn, the
  // selection centre belongs to whoever filled it.
  let drawn = null;
  onRoleChange(() => { rendered = ''; if (drawn) updateGrid(); });
  // Holding Shift trains a batch: the hint is an overlay on the same cells, so
  // no button moves while the key is down.
  const batch = held => { document.documentElement.toggleAttribute('data-batch', held); };
  addEventListener('keydown', event => { if (event.key === 'Shift') batch(true); });
  addEventListener('keyup', event => { if (event.key === 'Shift') batch(false); });
  addEventListener('blur', () => batch(false));
  let foundationKey = '';
  artReady.then(() => { rendered = ''; render(); });
  onCamps(() => { rendered = ''; render(); });

  function render() {
    if (!state || !rules) return;
    const scene = byId('scene');
    const { selected, queue, trainingRows } = selection;
    const key = selected.map(unit => unit.id).join(',');
    if (key !== selectionKey) {
      selectionKey = key;
      page = 'closed';
      commandPage = 0;
    }
    const garrison = shelter(), stance = scene.dataset.selectedStance;
    const view = shownCard();
    const signature = JSON.stringify([selected, queue, trainingRows, selection.upkeep, resource, state,
      garrison, stance, page, commandPage, formation, scene.dataset.orderMode, view, plan, warCamp.size, roleSignature()]);
    if (signature === rendered) return;
    rendered = signature;
    combatStatistics.select(selected);
    const card = drawSelection(selection, resource, state, rules, scene, garrison);
    drawn = { card, garrison, stance };
    updateGrid();
    const open = page !== 'closed' && page !== 'focus';
    text('command-context', open ? (page === 'military' ? 'Military buildings' : 'Economic buildings')
      : card.name || 'Select a unit');
    text('command-hint', plan || (open && scene.dataset.orderMode === 'build'
      ? scene.title || farm || 'Left-click a green footprint · drag walls or bridges bank to bank · Esc cancels'
      : scene.dataset.orderMode === 'role' ? 'Click the place on the map · right-click or Esc cancels'
      : open ? 'Choose a building · Esc closes the menu' : card.hint || ''));
  }
  // The Vassal switch is remembered between Castles, but it only counts where a Vassal is.
  function shownCard() {
    const card = byId('selection-content')?.dataset.card;
    return card === 'vassal' && byId('vassal-panel')?.hidden !== false ? undefined : card;
  }
  function updateGrid() {
    const content = byId('selection-content'), { card, garrison, stance } = drawn;
    const view = { card: shownCard(), show: next => { content.dataset.card = next; render(); } };
    commandPage = grid.update(roleCommands(card, describeCommands(card, state, garrison, rules,
      { page, formation, stance }), page, view), commandPage);
  }
  window.aoeBuildings = {
    techs: [],
    spies(gold, targets) {
      const tech = rules?.techs.find(t => t?.id === 'research-spies');
      if (!tech) return;
      const realms = Array.from(targets, id => window.aoeDiplomacy?.name?.(id) ?? 'Realm ' + (id + 1)).join(', ');
      if (tech.realms === realms && tech.cost[2] === gold) return;
      tech.realms = realms;
      tech.cost = [0, 0, gold, 0];
      tech.label = tech.name + (gold ? ' · ' + gold + ' gold' : '');
      tech.intel = realms ? gold + ' gold · Follow the Kings of ' + realms + ' for three minutes. Buy again to renew.'
        : 'No eligible King. Meet an enemy realm at war and exchange blows within ten game minutes.';
      rendered = '';
    },
    // Research tooltips arrive with the game content, before or after the catalog.
    // A civilisation's own technologies bring their effect with the seat's rules.
    setResearchTooltips(list) { tooltips = list; this.techs.forEach(tech => { tech.tooltip = tech.effect ?? tooltips[tech.index]; }); },
    catalog(values, research = []) {
      rules = readCatalog(values, research);
      this.techs = rules.list;
      this.buildings = rules.buildings;
      this.setResearchTooltips(tooltips);
      rendered = '';
    },
    nativeCatalog(rows) { installNative(rows); rendered = ''; },
    selection(value) { selection = value; },
    resource(value) { resource = value; },
    bind(send) { callback = send; this.command = send; },
    key: grid.key,
    ageProgress(age, fraction) {
      const bar = byId('age-progress');
      show('age-progress', Boolean(age));
      if (!age) return;
      const percent = Math.floor(Math.min(1, Math.max(0, fraction)) * 100);
      if (bar.style.getPropertyValue('--progress') !== percent + '%') bar.style.setProperty('--progress', percent + '%');
      set(bar.querySelector('small'), 'textContent', percent + '%');
      attribute(bar, 'aria-valuenow', percent);
      set(bar, 'title', 'Advancing to ' + ageNames[age] + ' Age · ' + percent + '%');
    },
    update(values, tower = []) {
      // The WASM slice expires when this callback returns. Keyboard and button
      // actions redraw from this small, browser-owned snapshot.
      const { foundations, transport, ...panel } = readBuildingState(values.slice(), tower);
      state = panel;
      window.aoeNavigation?.strategic?.building?.ready(state.build);
      text('age-name', ['I', 'II', 'III', 'IV'][state.age] + '  ' + ageNames[state.age] + ' Age');
      const age = byId('age');
      if (age) updateButtonTooltip(age, state.age === ageNames.length - 1
        ? 'Imperial Age reached'
        : ageNames[state.age] + ' Age · research the next age at the Town Center', 'Current age');
      const next = foundations.join(',');
      if (next !== foundationKey) {
        foundationKey = next;
        drawFoundations(foundations);
      }
      transportLoads(transport);
      render();
    },
    // `camp` says what a war camp would lay out and cost at the pointer.
    preview(values, camp = '') {
      const scene = byId('scene');
      const signature = values.join(',') + camp;
      if (scene === previewScene && signature === lastPreview) return;
      previewScene = scene;
      lastPreview = signature;
      attribute(scene, 'data-placement-valid', values[0] === 1);
      attribute(scene, 'data-placement-count', values[1] ?? 0);
      attribute(scene, 'data-placement-invalid', values[2] ?? 0);
      const reasons = ['', 'Drag between two land banks', 'Bridge is too long or has an invalid direction',
        'Bridge start must be on land', 'Bridge end must be on land', 'Not enough resources for this bridge',
        'Bridge tiles must be clear and cross water', 'Red pieces do not fit and are skipped',
        'No room is left for a farm around this building'];
      farm = { 9: 'Click to lay the farm here · the next one follows while Shift is held',
        10: 'Left-click a green footprint · hold Shift over a Town Center or Mill to lay farms around it',
        11: 'The ground around this building is not loaded or not explored yet',
        12: 'Insufficient resources, age or required buildings' }[values[3]] ?? '';
      set(scene, 'title', reasons[values[3] ?? 0] ?? '');
      if (camp !== plan) { plan = camp; if (plan) text('command-hint', plan); else render(); }
      if (!plan && page !== 'closed' && scene.dataset.orderMode === 'build') text('command-hint', scene.title || farm ||
        'Left-click a green footprint · drag walls or bridges bank to bank · Esc cancels');
    },
  };
}
