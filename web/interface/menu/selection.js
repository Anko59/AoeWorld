import { captainOfPlayer, titleOfPlayer } from '/interface/hierarchy/civ-titles.js';
import { isBuilding, isUnit, names, unitCommandRules, wildlife } from './catalog.js';

const resources = [
  ['Berry bush', 'food', 59], ['Tree', 'wood', 349], ['Gold deposit', 'gold', 66],
  ['Stone deposit', 'stone', 102], ['Shore fish', 'food', 53], ['Deep fish', 'food', 53],
];
const orderHints = {
  Villager: 'Right-click: work or move · Ctrl+right-click: queue move',
  Engineer: 'Right-click: build, repair or move · marches with a Captain and bridges rivers on his way',
  FishingShip: 'Right-click: fish or move',
  TransportShip: 'Load at the bank · sail · unload passengers',
  General: 'Right-click to march with the armies',
  Captain: 'Right-click to clear the route and destination',
  King: 'Choose your Town Center, Castle or Palace as capital. If your King dies, you lose the kingdom.',
  Steward: 'Garrison in an owned Town Center to manage the economy',
  Vassal: 'Garrison in an owned Castle to manage its domain',
  Monk: 'Right-click: collect relics, convert or move · heals nearby injured units automatically',
};

// A civilisation's own building has no row in the rules; its upkeep is still named.
export function describeBuilding(card, rule, tower, upkeep) {
  rule ??= {};
  const fields = [];
  const accepted = ['food', 'wood', 'gold', 'stone'].filter((_, index) => rule.dropOff & (1 << index));
  if (card.owned && accepted.length) {
    const resource = accepted.length === 4 ? 'resource' : card.kind === 'Dock' ? 'fish' : accepted.join(' and ');
    fields.push(resource[0].toUpperCase() + resource.slice(1) + ' drop-off');
  }
  if (rule.population) fields.push((fields.length ? 'supports ' : 'Supports ') + rule.population + ' population');
  if (rule.attack) fields.push(`Base ${rule.damage === 0 ? 'melee' : 'pierce'} attack ${rule.attack} · range ${rule.minRange}–${rule.range}`);
  if (tower.length) fields.push(`${tower[1]}/${tower[2]} melee/pierce armour`);
  if (card.owned && upkeep?.wood) {
    const wood = Number(upkeep.wood.toFixed(1)) + ' wood a minute';
    fields.push(upkeep.free ? `Free for another ${upkeep.free} min, then ${wood}` : 'Costs ' + wood);
  }
  return fields.join(' · ');
}

export function describeSelection(selected, resource, unitRules = {}) {
  if (resource) {
    const [name, stock, portrait] = resources[resource.kind];
    return {
      type: 'resource', name, owner: 'Natural resource', count: 1, kind: 'Resource',
      task: resource.amount ? '' : 'Exhausted', load: resource.amount + ' ' + stock + ' remaining',
      portrait: [portrait, stock], commands: [],
    };
  }
  const first = selected[0], count = selected.length;
  if (!first) return { type: 'empty', count: 0, commands: [], name: '', hint: 'Click to select · drag to select a group' };
  if (first.kind === 'Relic') return {
    type: 'relic', count: 1, commands: [], name: 'Relic', kind: 'Relic', owner: 'Neutral',
    portrait: [285, 'gold'], hint: 'Right-click with a Monk to collect this relic',
  };
  const owned = selected.every(actor => actor.owned);
  const buildings = selected.filter(actor => isBuilding(actor.kind)).length;
  const animal = wildlife.get(first.kind);
  const group = count > 1;
  const type = !owned && first.player >= 0 ? 'enemy' : group
    ? buildings === count ? 'buildings' : buildings ? 'mixed' : 'units'
    : animal ? 'animal' : buildings ? 'building' : 'unit';
  const available = actor => actor.owned && actor.hp > 0;
  const moveable = actor => available(actor) && (wildlife.get(actor.kind)?.herdable || isUnit(actor.kind));
  const fighters = selected.filter(actor => available(actor) && unitCommandRules(actor.kind, unitRules)?.stance);
  const moves = selected.some(moveable);
  const commands = [];
  if (moves) commands.push('move-units');
  if (moves || fighters.length) commands.push('stop-units');
  if (owned && !selected.some(a => a.kind === 'King') && selected.some(a => available(a) && !wildlife.has(a.kind))) commands.push('delete-units');
  if (selected.some(a => available(a) && isUnit(a.kind) && a.attack > 0)) commands.push('attack-move-units');
  if (fighters.some(a => a.kind !== 'General')) commands.push('patrol-units');
  if (fighters.length) commands.push('stance');
  if (selected.filter(a => available(a) && unitCommandRules(a.kind, unitRules)?.formation).length > 1) commands.push('formation');
  if (owned && count === 1 && first.kind === 'Captain') commands.push('captain-pacify');
  const baseName = names[first.kind] ?? (isBuilding(first.kind) ? 'Civilisation building' : 'Civilisation unit');
  const firstName = isBuilding(first.kind) ? baseName : titleOfPlayer(baseName, first.player);
  const groupKind = buildings === count ? 'buildings' : buildings ? 'units and buildings' : 'units';
  const groupName = selected.every(a => a.kind === first.kind)
    ? firstName + ' x' + count : count + ' ' + groupKind + ' selected';
  const captain = !group && ['General', 'Captain'].includes(first.kind) ? captainOfPlayer(first.player) : undefined;
  return {
    type, commands, count, owned, kind: first.kind, first, building: buildings === count,
    villagers: selected.some(a => available(a) && ['Villager', 'Engineer'].includes(a.kind)),
    ships: selected.some(a => available(a) && a.kind === 'FishingShip'),
    name: group ? groupName : firstName,
    lead: captain?.[0] ?? '', face: captain?.[first.kind === 'General' ? 2 : 1],
    owner: first.player < 0 ? 'Wildlife' : owned ? 'Your village' : window.aoeDiplomacy?.name(first.player) ?? 'Unknown realm',
    task: group ? '' : buildings ? '' : (first.task ?? '') + (first.resource && first.task === 'Gathering' ? ' ' + first.resource : ''),
    load: group || animal?.edible === false ? '' : animal ? first.amount + ' food remaining'
      : first.amount ? 'Carrying ' + first.amount + '/' + first.capacity + ' ' + first.resource : '',
    hp: group ? null : first.hp, maxHp: first.maxHp,
    combat: !group && !buildings ? 'Attack ' + first.attack + ' · Armour ' + first.melee + ' / ' + first.pierce + ' · Range ' + first.range : '',
    hint: type === 'enemy' ? 'You cannot command this player’s units or buildings'
      : animal?.herdable ? owned ? 'Right-click to herd livestock' : 'Right-click with a villager to lead this animal'
      : animal?.edible === false && !animal.predator ? 'This animal provides no food'
      : !owned && animal ? 'Select a villager to hunt this animal'
      : group ? moves ? 'Right-click to give this group an order' : ''
      : orderHints[first.kind] ?? (fighters.length ? 'Right-click: attack or move' : moves ? 'Right-click: move' : ''),
  };
}
