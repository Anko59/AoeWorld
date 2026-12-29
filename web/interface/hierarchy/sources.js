// Adapters from the manager state the client already receives (province JSON, Steward and
// General values, hero labels, far-view token rows) to the plain object managerCard takes.
// No new wire field is needed.
import { ownTitle } from './civ-titles.js';

const plural = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;
const states = ['idle', 'marching', 'fighting', 'retreating'];
const SQUAD_CAPACITY = [20, 15, 10, 5, 10];
const SQUADS = ['Infantry', 'Archers', 'Cavalry', 'Siege', 'Engineers'];
// What a General does about the water ahead; the codes of aoe_core::Crossing, from 1.
const CROSSINGS = ['', 'Engineers are laying a bridge', 'River ahead: no Engineer in this army to bridge it',
  'Water ahead: no known place for a bridge', 'Waiting at the river for wood and stone', 'Enemies hold the river bank'];
export const crossingText = values => CROSSINGS[values[16 + 4 * (values[15] ?? 0)] ?? 0] ?? '';
const ROLES = ['Infantry', 'Archers', 'Cavalry', 'Siege', 'Scouts'];
const waits = ['Training villagers', 'Census busy', 'At capacity', 'No Town Center', 'Food shortage', 'Housing shortage'];

export function governorManager(data, label = '') {
  const report = data.waits?.join(' · ') || label;
  const seated = data.towns.filter(town => town.seated);
  const villagers = seated.reduce((sum, town) => sum + (town.managed ?? 0), 0);
  const first = data.towns[0];
  const partial = data.stewards > seated.length;
  const under = [
    ...seated.map(town => ({ role: 'Steward', label: `${ownTitle('Steward')} · ${town.managed} / ${town.cap} villagers`, go: { building: town.id } })),
    ...(data.vassal?.seated ? [{ role: 'Vassal', label: `${ownTitle('Vassal')} · garrisoned in the Castle`, go: { building: data.vassal.castle } }] : []),
  ];
  return {
    role: 'Governor', place: `Province ${data.province}`, seat: 'seated in the province',
    area: `Province ${data.province} · ${plural(data.towns.length, 'town')}${partial ? ' listed' : ''}`,
    headcount: plural(villagers, 'villager') + (partial ? ' shown' : ''),
    limit: `${plural(data.stewards, 'Steward')} · ${plural(data.vassals, 'Vassal')} · ${plural(data.capacity, 'district')}`,
    order: { text: data.order || 'own judgement', held: data.held, source: data.held || !data.order || data.order === 'own judgement' ? '' : 'from the King' },
    report: report ? { text: report } : null,
    under, go: first ? { building: first.id } : undefined,
    count: { n: seated.length, max: Math.max(data.capacity, seated.length), what: 'Stewards' },
    give: 'governor-found-town', giveAtFoot: true, superior: { role: 'King', name: 'King', sub: 'you' },
  };
}

// values: the General panel array [id, army, state, training, pending, mix*5, count*5, squads, (leader, kind, size, state)*, crossing].
export function generalManager(values) {
  const [id, army, state, training] = values;
  const squads = values[15] ?? 0;
  const under = [];
  let retreating = 0;
  for (let n = 0; n < Math.min(11, squads); n++) {
    const [leader, kind, size, status] = values.slice(16 + n * 4, 20 + n * 4);
    if (status === 3) retreating++;
    under.push({ role: 'Captain', label: `${SQUADS[kind]} squad · ${size} · ${states[status]}`, go: { unit: leader },
      squad: { kind, size, capacity: SQUAD_CAPACITY[kind], state: states[status] } });
  }
  return {
    role: 'General', seat: 'in the field',
    area: plural(squads, 'squad'), headcount: plural(army, 'soldier'),
    order: { text: crossingText(values) || states[state] || 'idle', source: 'from the King' },
    report: { text: training === 1 ? 'training squad vacancies' : 'no training queued' },
    chips: retreating ? [`${plural(retreating, 'squad')} retreating`] : [],
    chain: [
      { role: 'King', name: 'King', sub: 'you' },
      { role: 'General', name: 'General', sub: 'in the field', current: true, go: { unit: id } },
      { name: plural(squads, 'squad'), sub: plural(army, 'soldier') },
    ],
    under, go: { unit: id },
    count: { n: squads, max: 11, what: `squads · ${plural(army, 'soldier')}` },
    give: 'general-attack',
  };
}

// label: "role · crew · report · order" as the Abbot and Ranger panels receive it.
// The main order of the crew heroes that have their own menu (card.js MENUS).
const GIVE = { Abbot: 'abbot-attach-general', Ranger: 'ranger-sweep' };
export function crewManager(role, label, held) {
  const [, crew, report, order] = label.split(' · ');
  return {
    role, seat: 'in the field', area: crew || '', give: GIVE[role],
    // The command line shows him between the King and his crew.
    ...(GIVE[role] && { chain: [
      { role: 'King', name: 'King', sub: 'you' },
      { role, name: role, sub: 'in the field', current: true },
      ...(crew ? [{ name: crew, sub: 'their crew' }] : []),
    ] }),
    order: { text: order || '', held, source: held || !order ? '' : 'from the King' },
    report: report ? { text: report } : null,
  };
}

// A Steward from the label Rust sends ("... · N/limit villagers managed · R in territory · why"),
// its settings [id, food, wood, gold, stone weights, cap, training] and, for the board,
// [town, governor's building, food, wood, gold, stone, other villagers].
const CREWS = ['Food', 'Wood', 'Gold', 'Stone'];
export function stewardManager(label, settings = [], crews = []) {
  const [, managed, residents, why] = label.split(' · ');
  const parts = /(\d+)\/(\d+)/.exec(managed ?? '');
  const manager = {
    role: 'Steward', seat: 'seated in a Town Center',
    area: residents || '', headcount: parts ? plural(Number(parts[1]), 'villager') : '',
    limit: parts ? `limit ${parts[2]}` : '',
    order: { text: 'manage the economy', source: 'from the Governor' },
    report: why ? { text: why } : null,
  };
  if (crews.length !== 7 || settings.length !== 7 || !parts) return manager;
  const [town, governor, ...counts] = crews;
  const weights = settings.slice(1, 5);
  // Villagers outside the client's view are not counted: then only the shares are shown.
  const complete = counts.reduce((sum, n) => sum + n, 0) === Number(parts[1]);
  const tiles = CREWS.map((name, i) => ({ name, count: complete ? counts[i] : null, note: `${weights[i]}% wanted` }));
  if (complete && counts[4]) tiles.push({ name: 'Idle', count: counts[4], note: 'or building' });
  return {
    ...manager,
    order: { text: CREWS.map((name, i) => `${name.toLowerCase()} ${weights[i]}`).join(' · '),
      source: governor < 0 ? 'from the King' : '' },
    count: { n: Number(parts[1]), max: Number(parts[2]), what: 'villagers' },
    chain: [
      { role: 'King', name: 'King', sub: 'you' },
      ...(governor < 0 ? [] : [{ role: 'Governor', name: 'Governor', sub: 'of the province', go: { building: governor } }]),
      { role: 'Steward', name: 'Steward', sub: 'seated here', current: true, go: { building: town } },
      { name: plural(Number(parts[1]), 'villager'), sub: residents || '' },
    ],
    under: tiles.map(crew => ({ role: 'Villager', crew,
      label: `${crew.name}: ${crew.count === null ? '' : `${plural(crew.count, 'villager')}, `}${crew.note}` })),
  };
}

// Far-view token rows (web/navigation/tokens.js).
export function stewardTokenManager(row) {
  const [castle, steward, , , , managed, residents, wait, food, wood, gold, stone, idle] = row;
  // On foot he has neither a Town Center nor a crew.
  if (castle < 0) return { role: 'Steward', seat: 'on the way', report: null, go: { unit: steward } };
  return {
    role: 'Steward', seat: `seated in Town Center ${castle}`,
    area: `${residents < 0 ? '?' : residents} residents`, headcount: managed >= 0 ? plural(managed, 'villager') : 'villagers unknown',
    order: { text: 'manage the economy', source: 'from the Governor' },
    report: { text: `food ${food} · wood ${wood} · gold ${gold} · stone ${stone} · ${idle} idle · ${wait === -1 ? 'inactive' : waits[wait] ?? 'evaluating'}` },
    go: { building: castle },
  };
}

export function armyTokenManager(row) {
  const [id, , , owned, , size, state, , , , ...counts] = row;
  if (!owned) return null;
  return {
    role: 'General', seat: 'in the field',
    area: ROLES.map((name, i) => counts[i] ? `${counts[i]} ${name.toLowerCase()}` : '').filter(Boolean).join(' · '),
    headcount: size < 0 ? '' : plural(size, 'soldier'),
    order: { text: states[state] ?? 'idle', source: 'from the King' },
    report: null, go: { unit: id },
  };
}
