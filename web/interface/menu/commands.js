import { buildableKinds, buildingKinds, id, names, price, techKinds, techName, trainingKinds } from './catalog.js';
import { buildSlots, researchCells, trainingCells } from './layout.js';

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
const singles = ['Vassal', 'General', 'Steward'];
const formations = ['Line', 'Box', 'Staggered', 'Flank'];
const stances = ['Aggressive', 'Defensive', 'Stand Ground', 'No Attack'];
const ageNames = ['Dark Age', 'Feudal Age', 'Castle Age', 'Imperial Age'];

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
    return [...options, { ...buildTabs[page === 'economy' ? 1 : 0], cell: 'V', key: 'V' },
      command('close-build-menu', 'Close building menu', ['cancel', 'delete'], 'closed', 'B', { escape: true })];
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
  if (card.villagers) general.unshift(...buildTabs);
  if (card.ships) general.push(construction('FishTrap', buildableKinds.indexOf('FishTrap') - 1, state, rules,
    second ? (card.villagers && patrol ? '1W' : '1Q') : 'Q'));
  if (shelter.enter) general.push(command('garrison', 'Garrison · choose a friendly shelter', ['garrison', 'towncenter'], [15, 0], 'T'));
  if (state.scouts) general.push(command('auto-scout',
    state.scouting === state.scouts ? 'Stop auto-scout' : 'Auto-scout', ['auto-scout', 'scout'],
    [0, buildableKinds.length + techKinds.length + 4], card.villagers ? '1E' : 'E', {
      pressed: state.scouting === 0 ? 'false' : state.scouting === state.scouts ? 'true' : 'mixed',
    }));
  if (transport) general.push(command('unload-transport', 'Unload passengers at a shore', ['ungarrison', 'move'], [4, 0],
    second ? '1D' : card.ships ? 'E' : 'Q', { disabled: state.cargo === 0 }));
  return second ? [...general, ...pageLinks('B')] : general;
}

function deleteCommand(cell) {
  return command('delete-units', 'Delete', ['delete', 'delete'], [3, 4], cell, { key: 'Delete', title: 'Delete (Del)' });
}

function pageLinks(cell) {
  return [
    action('more-commands', 'More commands', null, 'next', cell, { glyph: '›' }),
    action('previous-commands', 'Previous commands', null, 'previous', '1' + cell, { glyph: '‹' }),
  ];
}

function buildingCommands(card, state, shelter, rules) {
  const site = buildingKinds[state.kind], dock = site === 'Dock';
  const general = card.commands.includes('delete-units') ? [deleteCommand(site === 'TownCenter' ? 'C' : 'B')] : [];
  const end = buildableKinds.length + techKinds.length;
  if (state.progress < 1000) return [...general,
    command('cancel-construction', 'Cancel construction', ['cancel', 'delete'], [0, end], 'V', { key: '' })];

  if (shelter.capacity) general.push(
    command('ungarrison', 'Ungarrison all', ['ungarrison', 'move'], [15, 1], 'G', { disabled: !shelter.count }),
    command('back-to-work', 'Back to Work', ['back-to-work', 'villager'], [15, 2], site === 'Castle' ? 'D' : 'F', { disabled: !shelter.backToWork }),
  );
  if (shelter.bell) general.push(command('town-bell', 'Town Bell', ['town-bell', 'towncenter'], [15, 3], 'B'));
  const train = state.training.flatMap((code, index) => {
    if (!code) return [];
    const kind = trainingKinds[index];
    const { cost } = rules.units[index];
    return [entity(state.primary === index ? 'train-villager' : 'train-' + id(kind),
      'Train ' + names[kind], kind, [1, index], trainingCells[kind],
      { cost: price(cost), batch: !singles.includes(kind), ...withCode(code) })];
  });
  const research = state.researchAvailability.flatMap((code, index) => {
    const rule = rules.techs[index], kind = techKinds[index];
    if (rule.site !== state.kind) return [];
    return [action('research-' + id(kind), 'Research ' + techName(kind),
      ['technologies', rule.art, 'technology'], [0, buildableKinds.length + index],
      researchCells[kind], { cost: price(rule.cost), ...withCode(code),
        hidden: code === 0 || code === 3, className: 'research-command', tooltip: rule.tooltip })];
  });
  const commands = [...train, ...research, ...buildingActions(state), ...general];
  if (site === 'University') {
    commands.push(...pageLinks('V'));
    for (const entry of general) commands.push({ ...entry, page: 1 });
  }
  return commands;
}

function construction(kind, index, state, rules, key) {
  const rule = rules.buildings[buildingKinds.indexOf(kind)];
  const required = rule?.requires === undefined ? '' : names[buildingKinds[rule.requires]] ?? '';
  const cost = rule ? [price(rule.cost), required && 'needs ' + required].filter(Boolean).join(' · ') : '';
  const enabled = state.build[index] === 1;
  const reason = enabled ? '' : rule && rule.age > state.age ? 'requires ' + ageNames[rule.age] : 'Requirements or resources unavailable';
  return entity('build-' + id(kind), names[kind], kind, [0, index], key,
    { cost, disabled: !enabled, reason, className: 'build-command' });
}

function buildingActions(state) {
  const commands = [];
  const end = buildableKinds.length + techKinds.length;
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
