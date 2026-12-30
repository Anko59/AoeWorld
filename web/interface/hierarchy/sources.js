// Adapters from the manager state the client already receives (province JSON, Steward and
// Captain values, hero labels, far-view token rows) to the plain object managerCard takes.
// No new wire field is needed.
import { ownCaptainLeads, ownTitle } from './civ-titles.js';

const plural = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;
const states = ['idle', 'marching', 'fighting'];
export const COMPANY_CAPACITY = [20, 15, 10, 5, 1];
export const COMPANIES = ['Infantry', 'Archers', 'Cavalry', 'Siege', 'Engineer'];
// What a Captain does about the water ahead; the codes of aoe_core::Crossing, from 1.
const CROSSINGS = ['', 'Engineer is laying a bridge', 'River ahead: no free Engineer',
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

// values: the Captain panel array [id, soldierCount, state, training, pending, mix*5, count*5, companies, (leader, kind, size, state)*, crossing].
export function captainManager(values) {
  const [id, soldierCount, state, training] = values;
  const companies = values[15] ?? 0;
  const under = [];
  let engineers = 0;
  for (let n = 0; n < Math.min(11, companies); n++) {
    const [leader, kind, size, status] = values.slice(16 + n * 4, 20 + n * 4);
    if (kind === 4) engineers += size;
    const label = kind === 4 ? 'Engineer' : `${COMPANIES[kind]} company · ${size}`;
    under.push({ role: kind === 4 ? 'Engineer' : 'Sergeant', label: `${label} · ${states[status]}`, go: { unit: leader },
      company: { kind, size, capacity: COMPANY_CAPACITY[kind], state: states[status] } });
  }
  const fighting = companies - Number(engineers > 0);
  const formations = plural(fighting, 'company', 'companies');
  const soldiers = plural(soldierCount, 'soldier');
  return {
    role: 'Captain', seat: 'in the field', name: ownCaptainLeads(),
    area: formations, headcount: soldiers,
    order: { text: crossingText(values) || states[state] || 'idle', source: 'from the King' },
    report: { text: training === 1 ? 'training company vacancies' : 'no training queued' },
    chips: engineers ? [plural(engineers, 'Engineer')] : [],
    chain: [
      { role: 'King', name: 'King', sub: 'you' },
      { role: 'Captain', name: 'Captain', sub: 'in the field', current: true, go: { unit: id } },
      { name: formations, sub: soldiers },
    ],
    under, go: { unit: id },
    count: { n: fighting, max: 10, what: `companies · ${soldiers}` },
    give: 'captain-pacify',
  };
}

// label: "role · crew · report · order" as the Abbot and Ranger panels receive it.
// The main order of the crew heroes that have their own menu (card.js MENUS).
const GIVE = { Abbot: 'abbot-attach-captain', Ranger: 'ranger-sweep' };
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
    role: 'Captain', seat: 'in the field',
    area: ROLES.map((name, i) => counts[i] ? `${counts[i]} ${name.toLowerCase()}` : '').filter(Boolean).join(' · '),
    headcount: size < 0 ? '' : plural(size, 'soldier'),
    order: { text: states[state] ?? 'idle', source: 'from the King' },
    report: null, go: { unit: id },
  };
}
