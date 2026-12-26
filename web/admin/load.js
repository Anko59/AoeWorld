// From the server's answers (docs/admin.md) to the one object the displays read.
import { actorColour } from '/minimap.js';

const HISTORY = {
  a: ['food', 'wood', 'gold', 'stone', 'population', 'population_cap', 'villagers', 'tiles'],
  b: ['infantry', 'ranged', 'cavalry', 'siege', 'support', 'army_value', 'kills', 'losses'],
  c: ['food_rate', 'wood_rate', 'gold_rate', 'stone_rate'],
};
const POINTS = 120;
/** The dead of a war are told for each ten minutes of the game. */
const WAR_TICKS = 12_000;
const PHASES = ['movement', 'planning', 'steward_economy', 'combat', 'gathering', 'construction', 'spacing', 'orders', 'total'];

/** What each view needs besides the world of now and its history. */
const EXTRA = {
  war: { battles: '/admin/battles?top=12' },
  economy: { minutes: `/admin/minutes?points=${POINTS}&fields=work` },
  machine: { machine: '/admin/machine' },
};

/** Every answer by its name. One that is missing is left out: its display then says so. */
async function all(ask, paths) {
  const answers = await Promise.allSettled(Object.values(paths).map(path => ask(path)));
  return Object.fromEntries(Object.keys(paths).flatMap((name, i) => (answers[i].status === 'fulfilled' ? [[name, answers[i].value]] : [])));
}

export const askNow = async ask => ({ now: await ask('/spectate') });
/** The civilisation of every realm; it never changes in a match. `/spectate` writes the world's number in base sixteen. */
export async function askCivilisations(ask, world) {
  const seats = world ? await ask(`/civilisations/match/${BigInt(`0x${world}`)}`).catch(() => []) : [];
  return { civilisations: new Map(seats.map(({ player, name }) => [player, name])) };
}
export const askExtra = (ask, view) => all(ask, EXTRA[view] ?? {});
export const askHistory = ask => all(ask, {
  ...Object.fromEntries(Object.entries(HISTORY).map(([key, fields]) => [key, `/admin/history?points=${POINTS}&fields=${fields}`])),
  pairs: `/admin/encounters?step=${WAR_TICKS}`, events: '/admin/events', land: '/admin/land',
});

/** The values of one field on even steps of time, straight between two readings. */
function even(answer, id, field, steps, tick) {
  const values = answer?.realms[id]?.[field], ticks = answer?.ticks ?? [];
  let i = 0;
  return Array.from({ length: steps }, (_, step) => {
    const at = step * tick;
    while (i + 1 < ticks.length && ticks[i + 1] <= at) i += 1;
    if (!values?.length || ticks[0] > at) return 0;
    const [here, next] = [values[i] ?? 0, values[i + 1] ?? values[i] ?? 0];
    return i + 1 < ticks.length ? here + ((next - here) * (at - ticks[i])) / (ticks[i + 1] - ticks[i]) : here;
  });
}
const add = (...lists) => lists[0].map((_, i) => lists.reduce((all, list) => all + list[i], 0));

function realmOf(player) {
  const { id, name, kind, status, age, score, units = {}, buildings = {}, resources = {}, town_centers = [], idle_villagers, waste, ai_name, level, colour } = player;
  return {
    id, name: name ?? `Realm ${id}`, you: kind === 'human', alive: status === 'alive', age, score, units, buildings, stock: resources, idle: idle_villagers,
    castles: buildings.Castle ?? 0, tcs: town_centers.map(({ x, y }) => [x, y]), waste: waste?.per_minute, colour: colour == null ? undefined : actorColour(colour),
    plays: ai_name && [ai_name, level].filter(Boolean).join(', '),
  };
}

function machineOf(rows, hz) {
  const minutes = tick => tick / hz / 60;
  let before = null;
  const server = rows.filter(row => row.kind === 'server').map(row => {
    const cpu = row.rust_ai?.cpu_ms ?? 0;
    // The counter starts again when the game is loaded.
    const ai = before == null || cpu < before ? 0 : cpu - before;
    before = cpu;
    return { t: minutes(row.tick), tps: row.ticks_per_second, units: row.units, ai, memory: row.memory, processor: row.processor,
      ph: PHASES.map(name => (row.phases_us[name]?.p50_us ?? 0) / 1000) };
  });
  const client = rows.filter(row => row.kind === 'client').map(row => ({ t: minutes(row.tick), f: row.report.frame_ms, memory: row.report.memory }));
  return { server, client, phaseNames: PHASES };
}

/** `answers`: what `askNow`, `askHistory` and `askExtra` gave, one over the other. */
export function arrange(answers) {
  const { now, civilisations, a, b, c, pairs, events, land, battles, minutes, machine } = answers;
  const told = a ?? b ?? c, hz = told?.hz ?? 20, end = Math.max(told?.now ?? 0, 60 * hz);
  // Rare numbers of players: the list is the index of every other list.
  const realms = now.players.map(realmOf).map((realm, index) => ({ ...realm, civ: civilisations?.get(realm.id), number: realm.id, id: index }));
  const index = new Map(realms.map(realm => [realm.number, realm.id]));
  const tick = end / POINTS, step = tick / hz / 60, steps = POINTS + 1;
  const of = (answer, field) => realms.map(realm => even(answer, realm.number, field, steps, tick));
  const each = (...lists) => realms.map((_, i) => add(...lists.map(list => list[i])));
  const rate = field => of(c, `${field}_rate`).map(values => values.map(value => value * step));
  const series = {
    stock: each(...['food', 'wood', 'gold', 'stone'].map(field => of(a, field))), pop: of(a, 'population'), cap: of(a, 'population_cap'), vil: of(a, 'villagers'), tiles: of(a, 'tiles'),
    inf: of(b, 'infantry'), ran: of(b, 'ranged'), cav: of(b, 'cavalry'), sie: of(b, 'siege'), sup: of(b, 'support'), value: of(b, 'army_value'), kills: of(b, 'kills'), losses: of(b, 'losses'),
    food: rate('food'), wood: rate('wood'), gold: rate('gold'), stone: rate('stone'),
  };
  const at = ticks => ticks / tick;
  const known = ({ id }) => index.has(id);
  const battleOf = battle => ({ ...battle, at: battle.from / hz / 60, sides: battle.sides.filter(known).map(side => ({ ...side, id: index.get(side.id) })) });
  return {
    name: now.world_name ?? '', side: now.side, minutes: step, n: steps, realms, series, warStep: WAR_TICKS / tick,
    war: (pairs?.pairs ?? []).filter(([p, q]) => index.has(p) && index.has(q)).map(([p, q, total, , parts]) => [index.get(p), index.get(q), total, parts ?? [[0, total]]]),
    armies: now.armies.filter(({ player }) => index.has(player)).map(({ player, size, x, y }) => [index.get(player), size, x, y]),
    fights: now.fights.map(({ x, y, fighters, players }) => [x, y, fighters, Object.fromEntries(Object.entries(players).filter(([id]) => index.has(+id)).map(([id, men]) => [index.get(+id), men]))]).sort((p, q) => q[2] - p[2]),
    events: (events?.events ?? []).filter(known).map(event => ({ ...event, at: at(event.tick), until: event.until == null ? undefined : at(event.until), id: index.get(event.id), by: index.get(event.by), with: index.get(event.with) })),
    land: land?.changes.length ? land.changes.map(([when, province, holder]) => [at(when), province, index.get(holder)]) : undefined,
    battles: battles && { largest: battles.battles.map(battleOf), fought: battles.fought },
    work: minutes && minutes.minutes.map(({ tick: when, realms: rows }) => ({ at: at(when), work: rows.reduce((all, { work }) => all.map((men, i) => men + work[i]), Array(7).fill(0)) })),
    ...(machine && machineOf(machine.rows, hz)),
  };
}

const canvasOf = (width, height) => Object.assign(document.createElement('canvas'), { width, height });

/** The ground and the provinces of the map; neither changes while the match lasts. */
export async function askGround(hash) {
  const [{ decodeMinimap }, { decodeCells }] = await Promise.all([import('/minimap.js'), import('/navigation/landscape/provinces/fills.js')]);
  const [ground, provinces] = await Promise.all(['minimap', 'provinces'].map(name => fetch(`/maps/${hash}/${name}`).then(answer => (answer.ok ? answer : null)).catch(() => null)));
  const picture = ground && decodeMinimap(await ground.arrayBuffer());
  const canvas = canvasOf(picture?.samples ?? 1, picture?.samples ?? 1);
  if (picture) canvas.getContext('2d').putImageData(new ImageData(picture.rgba, picture.samples), 0, 0);
  const view = provinces && await provinces.json();
  if (!view) return { ground: canvas, ids: new Uint32Array(1), side: 1, labels: [] };
  return { ground: canvas, ids: decodeCells(view.cells, view.samples), side: view.samples, labels: view.labels };
}
