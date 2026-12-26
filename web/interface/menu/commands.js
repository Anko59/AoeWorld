import { buildableKinds, buildingKinds, FARM_TIP, id, names, nativeEntry, price, techCodes, trainingKinds } from './catalog.js';
import { camp, campPrice, campTitle, ownPrice, ownTitle } from './camp.js';
import { buildSlots, gridKeys, trainingCells } from './layout.js';

const disabledReasons = ['Unavailable', '', 'requires Feudal Age', 'Already researched',
  'Technology already queued', 'Not enough food', 'Not enough wood',
  'Not enough gold', 'Not enough stone', 'Production queue is full', 'Building is under construction',
  'Requires prerequisite buildings or technology', 'Select your own building', 'requires Castle Age',
  'A Steward is queued or garrisoned in this Town Center', 'requires Imperial Age'];

const action = (id, label, icon, order, position, props) => {
  const cell = position.at(-1);
  return { id, label, icon, order, cell, page: position.length === 2 ? 1 : 0, key: cell, ...props };
};
const command = (id, label, art, order, key, props) => action(id, label, ['commands', ...art], order, key, props);
const entity = (id, label, kind, order, key, props) => action(id, label, ['entity', kind], order, key, props);
const withCode = code => ({ disabled: code !== 1, reason: disabledReasons[code] });
// Managers are trained one at a time: Shift must never queue five Vassals.
const singles = ['Vassal', 'General', 'Steward', 'Governor', 'Abbot', 'Ranger', 'Captain', 'Merchant', 'Pioneer',
  'Chancellor', 'Marshal', 'Admiral', 'Spymaster', 'HighChaplain', 'MasterOfCoin'];
const formations = ['Line', 'Box', 'Staggered', 'Flank'];
const stances = ['Aggressive', 'Defensive', 'Stand Ground', 'No Attack'];
const ageNames = ['Dark Age', 'Feudal Age', 'Castle Age', 'Imperial Age'];

// A scout stands idle only when no unexplored ground is left that it can reach.
// Its card says so, for one that waits closed in by trees looks forgotten.
export const scoutTask = (card, { scoutsDone }) =>
  card.type === 'unit' && scoutsDone ? 'No way to unexplored ground' : card.task;

const scoutTitle = ({ scouts, scouting, scoutsDone }) => {
  const title = scouting === scouts ? 'Stop auto-scout' : 'Auto-scout';
  if (!scoutsDone) return title;
  const who = scouting === 1 ? 'it can' : `${scoutsDone} of ${scouting} can`;
  return `${title} · nothing left to explore that ${who} reach`;
};

export function describeCommands(card, state, shelter, rules, { page, stance, formation }) {
  const buildTabs = [
    command('build-menu', 'Economic buildings', ['build', 'towncenter'], 'economy', 'Q'),
    command('build-military-menu', 'Military buildings', ['military', 'soldier'], 'military', 'W'),
  ];
  if (card.villagers && page !== 'closed') {
    const options = buildableKinds.flatMap((kind, index) => {
      const cell = buildSlots[page][kind];
      if (!cell || !rules.buildings[index]?.buildable) return [];
      return [construction(kind, (index + buildableKinds.length - 1) % buildableKinds.length, state, rules, cell)];
    });
    const commands = [...options, { ...buildTabs[page === 'economy' ? 1 : 0], cell: 'V', key: 'V' },
      command('close-build-menu', 'Close building menu', ['cancel', 'delete'], 'closed', 'B', { escape: true })];
    return appendNativeCommands(commands, nativeCommands(state, 1, page));
  }
  if (card.owned && card.building && state.kind >= 0) return buildingCommands(card, state, shelter, rules);

  const patrol = card.commands.includes('patrol-units');
  const transport = state.cargo !== null;
  // Villagers own Q/W, patrol owns Q for fighters, and the two ship actions
  // normally share Q. Mixed groups keep the primary card intact.
  const second = (card.villagers && (patrol || card.ships || transport || state.scouts)) ||
    (patrol && (card.ships || transport));
  const move = card.villagers ? 'E' : patrol || card.ships || transport ? 'W' : 'Q';
  const controls = {
    'move-units': [command('move-units', 'Move · choose a destination', ['move', 'move'], [3, 2], move)],
    'stop-units': [command('stop-units', 'Stop selected units', ['stop', 'stop'], [3, 1], 'G')],
    'delete-units': [deleteCommand(second ? '1C' : 'B')],
    'attack-move-units': [command('attack-move-units', 'Attack move', ['attack-move', 'soldier'], [6, 0], 'R')],
    'patrol-units': [command('patrol-units', 'Patrol between this position and the destination', ['patrol', 'move'], [6, 1], card.villagers ? '1Q' : 'Q')],
    'general-only-move': [entity('general-only-move', 'General only · move without the army', 'General', [8, 0], 'E')],
    formation: formations.map((name, index) =>
      command('formation-' + id(name), name + ' formation', ['formation-' + id(name), 'soldier'],
        [5, index], 'ZXCV'[index], { pressed: String(formation === index), className: 'formation-command' })),
    stance: stances.map((name, index) =>
      command('stance-' + id(name), name, ['stance-' + id(name), 'soldier'],
        [7, index], 'ASDF'[index], { pressed: String(String(index) === stance) })),
  };
  const general = card.commands.flatMap(key => controls[key]);
  if (card.villagers) {
    const own = camp.chosen;
    const cost = own < 0 ? campPrice(0, rules.buildings, state.build) : ownPrice(own, rules.buildings, state.build);
    general.unshift(...buildTabs, command('war-camp', 'War camp · ' + (own < 0 ? campTitle(0) : ownTitle(own)), ['military', 'soldier'],
      own < 0 ? [32, 0, camp.size] : [33, own],
      second ? '1A' : 'A', { cost, disabled: !cost, reason: cost ? '' : 'needs a building of it that you can build' }),
    command('edit-camp', 'Edit war camp · choose its buildings and where they stand', ['build', 'soldier'],
      () => window.aoeCamps?.open(), second ? '1S' : 'S'));
  }
  if (card.ships) general.push(construction('FishTrap', buildableKinds.indexOf('FishTrap') - 1, state, rules,
    second ? (card.villagers && patrol ? '1W' : '1Q') : 'Q'));
  if (shelter.enter) general.push(command('garrison', 'Garrison · choose a friendly shelter', ['garrison', 'towncenter'], [15, 0], 'T'));
  if (state.scouts) general.push(command('auto-scout',
    scoutTitle(state), ['auto-scout', 'scout'],
    [0, buildableKinds.length + techCodes + 4], card.villagers ? '1E' : 'E', {
      pressed: state.scouting === 0 ? 'false' : state.scouting === state.scouts ? 'true' : 'mixed',
    }));
  if (transport) {
    const [actionId, title] = state.cargo === 0
      ? ['ferry-army', 'Ferry nearby army to a shore']
      : ['unload-transport', 'Unload passengers at a shore'];
    general.push(command(actionId, title, ['ungarrison', 'move'], [4, 0],
      second ? '1D' : card.ships ? 'E' : 'Q'));
  }
  return second ? [...general, ...pageLinks('B')] : general;
}

function deleteCommand(cell) {
  return command('delete-units', 'Delete', ['delete', 'delete'], [3, 4], cell, { key: 'Delete', title: 'Delete (Del)' });
}

function pageLinks(cell) {
  return [pageLink('next', 0, cell), pageLink('previous', 1, cell)];
}

function pageLink(order, page, cell) {
  return order === 'next'
    ? action('more-commands', 'More commands', null, order, cell, { page, glyph: '›' })
    : action('previous-commands', 'Previous commands', null, order, cell, { page, glyph: '‹' });
}

function buildingCommands(card, state, shelter, rules) {
  const site = buildingKinds[state.kind];
  const general = card.commands.includes('delete-units') ? [deleteCommand(site === 'TownCenter' ? 'C' : 'B')] : [];
  const end = buildableKinds.length + techCodes;
  if (state.progress < 1000) return [...general,
    command('cancel-construction', 'Cancel construction', ['cancel', 'delete'], [0, end], 'V')];

  // Council seats never leave the Palace.
  if (shelter.capacity && site !== 'Wonder') general.push(
    command('ungarrison', 'Ungarrison all', ['ungarrison', 'move'], [15, 1], 'G', { disabled: !shelter.count }),
    command('back-to-work', 'Back to Work', ['back-to-work', 'villager'], [15, 2], site === 'Castle' ? 'D' : 'F', { disabled: !shelter.backToWork }),
  );
  if (shelter.bell) general.push(command('town-bell', 'Town Bell', ['town-bell', 'towncenter'], [15, 3], 'B'));
  const train = state.training.flatMap((code, index) => {
    if (!code) return [];
    const kind = trainingKinds[index];
    const { cost, eats } = rules.units[index];
    return [entity(state.primary === index ? 'train-villager' : 'train-' + id(kind),
      'Train ' + names[kind], kind, [1, index], trainingCells[kind],
      { cost: price(cost), costData: cost, eats, batch: !singles.includes(kind), ...withCode(code) })];
  });
  const research = state.researchAvailability.flatMap((code, index) => {
    const tech = rules.techs?.[index];
    return tech?.site === state.kind ? [researchCommand(tech, code)] : [];
  });
  const links = site === 'University' || research.some(entry => !entry.hidden && entry.page) ? pageLinks('V') : [];
  // A research on the cell of a unit being trained, a page arrow or a command of the
  // building (Back to Work, Town Bell, Delete) moves to a free one.
  const actions = buildingActions(state);
  const copies = links.length ? general.map(entry => ({ ...entry, page: 1 })) : [];
  const taken = new Set([...train, ...links, ...actions, ...general, ...copies]
    .map(entry => entry.page + entry.cell));
  const moves = entry => !entry.hidden && taken.has(entry.page + entry.cell);
  const commands = [...train, ...research.filter(entry => !moves(entry)), ...actions, ...general];
  if (links.length) commands.push(...links, ...copies);
  return appendNativeCommands(commands, [...research.filter(moves), ...nativeCommands(state, 0)]);
}

// The cell counts across the grid, then on to further pages.
function researchCommand(tech, code) {
  const cell = gridKeys[tech.cell % gridKeys.length];
  return action(tech.id, 'Research ' + tech.name, ['technologies', tech.art, 'technology'],
    [0, buildableKinds.length + tech.index], cell, { page: Math.floor(tech.cell / gridKeys.length),
      cost: price(tech.cost), ...withCode(code), hidden: code === 0 || code === 3,
      className: 'research-command', tooltip: tech.tooltip });
}

function nativeCommands(state, category, page) {
  const actions = [];
  const rows = state.native ?? [];
  for (let i = 0; i < rows.length; i += 3) {
    const [group, code, availability] = rows.slice(i, i + 3);
    if (group !== category) continue;
    const row = nativeEntry(group, code);
    if (!row || (group === 1 && page !== (row.flag ? 'military' : 'economy'))) continue;
    const prefix = ['Train ', ''][group];
    const actionId = ['train-', 'build-'][group] + id(row.name) + '-' + code;
    const props = { ...withCode(availability), cost: price(row.cost), eats: row.eats, batch: group === 0,
      className: group === 1 ? 'build-command' : '' };
    const order = [[1, code], [27, code]][group];
    actions.push(entity(actionId, prefix + row.name, row.kind, order, '', props));
  }
  return actions;
}

export function appendNativeCommands(commands, native) {
  if (!native.length) return commands;
  const cells = Array.from(gridKeys);
  const page = commands.reduce((last, entry) => entry.hidden ? last : Math.max(last, entry.page), 0);
  const current = commands.filter(entry => entry.page === page);
  const free = cells.filter(cell => !current.some(entry => entry.cell === cell));
  const place = (groups, page, slots) => groups.flatMap((group, index) =>
    group.map(entry => ({ ...entry, page, cell: slots[index], key: slots[index] })));
  const pending = native.map(entry => [entry]);
  if (pending.length <= free.length) return [...commands, ...place(pending, page, free)];

  // A full card moves its last ordinary command to make room for navigation.
  // Move the entire cell so that alternative ranks still share their key.
  const next = free.pop() ?? cells.findLast(cell =>
    current.every(entry => entry.cell !== cell || Array.isArray(entry.order) && entry.key !== 'Delete'));
  const displaced = current.filter(entry => entry.cell === next);
  const result = commands.filter(entry => entry.page !== page || entry.cell !== next);
  result.push(...place(pending.splice(0, free.length), page, free), pageLink('next', page, next));
  if (displaced.length) pending.unshift(displaced);

  const content = cells.slice(0, -2);
  for (let extra = page + 1; pending.length; extra++) {
    result.push(...place(pending.splice(0, content.length), extra, content), pageLink('previous', extra, 'B'));
    if (pending.length) result.push(pageLink('next', extra, 'V'));
  }
  return result;
}

function construction(kind, index, state, rules, key) {
  const rule = rules.buildings[buildingKinds.indexOf(kind)];
  const required = rule?.requires === undefined ? '' : names[buildingKinds[rule.requires]] ?? '';
  const cost = rule ? [price(rule.cost), required && 'needs ' + required].filter(Boolean).join(' · ') : '';
  const enabled = state.build[index] === 1;
  const reason = enabled ? '' : rule && rule.age > state.age ? 'requires ' + ageNames[rule.age] : 'Requirements or resources unavailable';
  return entity('build-' + id(kind), names[kind], kind, [0, index], key,
    { cost, disabled: !enabled, reason: reason || (kind === 'Farm' ? FARM_TIP : ''), className: 'build-command' });
}

function buildingActions(state) {
  const commands = [];
  const end = buildableKinds.length + techCodes;
  if (state.reseed !== null) {
    commands.push(
      entity('add-farm-reseed', 'Queue farm reseed', 'Farm', [0, end + 2], 'R',
        { disabled: !state.reseed.add, cost: state.reseed.cost + ' wood' }),
      entity('remove-farm-reseed', 'Remove farm reseed', 'Farm', [0, end + 3], 'T',
        { disabled: !state.reseed.remove, cost: 'refund ' + state.reseed.cost + ' wood' }),
    );
  }
  if (state.market) {
    for (const [index, resource] of ['wood', 'food', 'stone'].entries()) {
      for (const [offset, side, sign] of [[0, 'Buy', '+'], [3, 'Sell', '−']]) {
        const value = state.market[9 + offset + index];
        commands.push(action('market-' + side.toLowerCase() + '-' + resource,
          side + ' 100 ' + resource + ' for ' + value + ' gold', ['resources', resource, resource],
          [2, offset + index], (offset ? 'SDF' : 'XCV')[index], { badge: sign, price: state.market[index], disabled: state.market[3 + offset + index] !== 1 }));
      }
    }
  }
  return commands;
}
