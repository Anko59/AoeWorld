// Role orders in the command grid (#2012). A selected manager's card reports here what it
// manages; the grid then shows that role's orders in place of the unit commands. An order that
// names a place arms Rust's targeting (action 31): the next click on the map sends it.
import { id as slug } from './catalog.js';
import { appendNativeCommands } from './commands.js';

const roles = new Map();
let changed = () => {}, last = '';

// A panel calls this with its manager, or null when it hides.
export function reportRole(role, value) {
  if (value) roles.set(role, value);
  else roles.delete(role);
  const next = roleSignature();
  if (next !== last) { last = next; changed(); }
}
export const roleSignature = () => JSON.stringify([...roles]);
export const onRoleChange = callback => { changed = callback; };

// A cell of the grid; its hotkey is the role's letter, not the cell's.
const order = (id, label, icon, order, cell, key, props) =>
  ({ id, label, icon, order, cell, key, page: 0, ...props });
const art = (...ident) => ['commands', ...ident];

const presets = [
  ['Food', [100, 0, 0, 0]], ['Wood', [0, 100, 0, 0]], ['Gold', [0, 0, 100, 0]],
  ['Stone', [0, 0, 0, 100]], ['Balanced', [25, 25, 25, 25]],
];

function focusPage(focus) {
  const cells = 'QWERT';
  return [...presets.map(([name, weights], index) => order('focus-' + slug(name), 'Focus ' + name.toLowerCase(),
    name === 'Balanced' ? ['entity', 'Villager'] : ['resources', name.toLowerCase(), name.toLowerCase()],
    () => focus(weights), cells[index], cells[index])),
    order('focus-back', 'Back', art('cancel', 'delete'), 'closed', 'B', 'B', { escape: true })];
}

const focusOrder = (cell, key) => order('role-focus', 'Focus · choose a resource',
  ['resources', 'food', 'food'], 'focus', cell, key);

function general(state, keep) {
  return [
    order('general-march', 'March · the army walks to the place you click', art('move', 'move'), [3, 2], 'Q', 'M'),
    order('general-attack', 'Attack · the army fights its way to the place you click',
      art('attack-move', 'soldier'), [6, 0], 'W', 'A'),
    order('general-retreat', 'Retreat · march home to his Castle', ['entity', 'Castle'], [30, 0], 'E', 'R'),
    order('general-hold', 'Hold · stop here', art('stop', 'stop'), [3, 1], 'R', 'G'),
    order('general-recruit', state.training ? 'Stop recruiting' : 'Recruit · fill the squad vacancies',
      ['entity', 'Militia'], [9, Number(!state.training)], 'T', 'C', { pressed: String(state.training) }),
    order('general-only-move', 'General only · move without the army', ['entity', 'General'], [8, 0], 'A', 'E'),
    ...keep,
  ];
}

const heroOrders = {
  Abbot: [
    order('abbot-attach-general', 'Attach to a General · click him: the monks heal his army',
      ['entity', 'General'], [31, 7], 'Q', 'Q'),
    order('abbot-attach-town', 'Serve a town · click it: the monks fetch relics for its Monastery',
      ['entity', 'Monastery'], [31, 8], 'W', 'W'),
    order('abbot-collect-relics', 'Collect relics around the Abbot', ['entity', 'Monk'], [18, 9], 'E', 'E'),
    order('abbot-release', 'Release · the Abbot decides again', art('cancel', 'delete'), [18, 10], 'R', 'R'),
  ],
  Ranger: [
    order('ranger-sweep', 'Sweep · click a place for the scouts to search', art('auto-scout', 'scout'), [31, 11], 'Q', 'Q'),
    order('ranger-watch', 'Watch · click a place for the scouts to guard', ['entity', 'Outpost'], [31, 12], 'W', 'W'),
    order('ranger-release', 'Release · the Ranger decides again', art('cancel', 'delete'), [18, 13], 'E', 'E'),
  ],
};

// A field hero keeps Move, Stop and Delete beside his role orders.
function hero(card, commands) {
  const keep = commands.filter(entry => ['move-units', 'stop-units', 'delete-units'].includes(entry.id))
    .map(entry => entry.id === 'move-units' ? { ...entry, cell: 'A', key: 'M', page: 0 } : { ...entry, page: 0 });
  return [...heroOrders[card.kind], ...keep];
}

function governor(building, page, state, send) {
  if (page === 'focus') return focusPage(state.focus);
  return [
    focusOrder('Q', 'R'),
    order('governor-found-town', 'Found a town · click where', ['entity', 'TownCenter'], [31, 4], 'W', 'F'),
    order('governor-train-steward', 'Train a Steward · click a Town Center', ['entity', 'Steward'], [31, 5], 'E', 'T'),
    order('governor-release', 'Release · the Governor decides again', art('cancel', 'delete'), [18, 6], 'R', 'E'),
    order('governor-building', 'Building commands', ['entity', building.kind], () => send('building'), 'V', 'V'),
  ];
}

// The grid for this selection: `commands` unchanged unless a manager is what is selected.
export function roleCommands(card, commands, page, view) {
  const single = card.count === 1 && card.owned;
  if (single && card.kind === 'General' && roles.has('General')) {
    return general(roles.get('General'), commands.filter(entry => entry.id === 'delete-units'));
  }
  if (single && heroOrders[card.kind] && roles.has(card.kind)) return hero(card, commands);
  if (!single || !card.building) return commands;
  const seated = roles.get('Governor');
  if (seated && view.card !== 'building' && view.card !== 'vassal') {
    return governor(card, page, seated, view.show);
  }
  const steward = roles.get('Steward');
  if (card.kind !== 'TownCenter' || !steward) return commands;
  if (page === 'focus') return focusPage(steward.focus);
  return appendNativeCommands(commands, [
    focusOrder('', ''),
    order('steward-train-toggle', steward.training ? 'Steward: stop training' : 'Steward: train villagers',
      steward.training ? art('stop', 'stop') : ['entity', 'TownCenter'], steward.toggle, '', '', { pressed: String(steward.training) }),
    order('steward-dismiss-idle', 'Dismiss idle villagers outside the crews', art('cancel', 'delete'), [18, 1], '', ''),
  ]);
}
