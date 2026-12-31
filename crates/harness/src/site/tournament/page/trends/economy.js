// Villagers and their work, what realms hold in store, and the managers.
import { h, number, plural } from '../dom.js';
import { ALIKE, bars, big, block, dated, FEW, lines, parts, percent, tidy, wide } from './parts.js';

const WORK = [
  ['Farming', ['Farming', 'Seeding'], '--series-6'],
  ['Gathering and carrying home', ['Gathering', 'Returning', 'Carrying'], '--series-4'],
  ['Hunting, fishing, herding', ['Hunting', 'Fishing', 'Shepherding'], '--series-3'],
  ['Building', ['Building'], '--series-1'],
  ['Walking', ['Moving'], '--series-7'],
  ['Idle', ['Idle'], '--series-8'],
];

const shares = (tasks) => WORK.map(([name, keys, colour]) => ({ name, colour, value: keys.reduce((n, k) => n + (tasks[k] ?? 0), 0) }));

export function economy({ stats, days, by, total }) {
  const logs = total((d) => d.logs);
  const tasks = {};
  for (const d of by) for (const [k, n] of Object.entries(d.log_tasks)) tasks[k] = (tasks[k] ?? 0) + n;
  const all = shares(tasks).reduce((n, p) => n + p.value, 0);
  const villager = stats.kinds.findIndex((k) => k.name === 'Villager');
  const slots = stats.by_minute.filter((m) => m.games >= 10);
  const minutes = slots.map((_, i) => `${i * 5}`);
  const logged = stats.by_minute.filter((m) => m.logs >= 5);
  const stock = (at) => logged.map((m) => (m.log_stock[0] ? m.log_stock[at] / m.log_stock[0] : null));
  const share = (d) => {
    const n = shares(d.log_tasks).reduce((a, p) => a + p.value, 0);
    return n && d.logs >= FEW ? (100 * (d.log_tasks.Idle ?? 0)) / n : null;
  };
  const daily = by.map(share);
  const seen = daily.map((v, i) => [v, days[i]]).filter(([v]) => v !== null);
  const [first, last] = [seen[0], seen.at(-1)];
  const average = percent(tasks.Idle ?? 0, all);
  const title = seen.length > 1 && Math.round(first[0]) !== Math.round(last[0])
    ? `Idle Villagers ${last[0] < first[0] ? 'fell' : 'rose'} from ${Math.round(first[0])}% to ${Math.round(last[0])}%`
    : `${average} of Villagers stand idle in the first hour`;
  const resources = [['Food', '--series-8'], ['Wood', '--series-6'], ['Gold', '--series-4'], ['Stone', '--series-7']];
  const gathered = {};
  for (const d of by) for (const [k, n] of Object.entries(d.log_gathers)) gathered[k] = (gathered[k] ?? 0) + n;
  const idling = stats.by_minute.filter((m) => m.logs >= 5).slice(1);
  const delivering = stats.by_minute.filter((m) => m.log_delivered[0] > 0);
  const later = 'Recorded from games played after this was added. None is in yet.';
  return [
    wide(block(all ? title : 'Economy', `${plural(logs, 'game')} with a full record, first hour, counted every five minutes. ${average} idle over all of them.`,
      parts(shares(tasks)))),
    block('Idle Villagers through a game', `Percent of Villagers, by minute. Fully recorded games of 90 minutes or more, all days.`,
      lines('Idle share by minute', idling.map((_, i) => `${(i + 1) * 5}`), [{ name: 'Idle', colour: '--series-8', values: idling.map((m) => {
        const n = shares(m.log_tasks).reduce((a, p) => a + p.value, 0);
        return n ? (100 * (m.log_tasks.Idle ?? 0)) / n : null;
      }) }], { words: 'minute of the game', format: (v) => `${Math.round(v)}%` })),
    block('What Villagers gather', Object.keys(gathered).length ? 'Villagers on each resource, first hour.' : later,
      Object.keys(gathered).length ? parts(resources.map(([name, colour]) => ({ name, colour, value: gathered[name] ?? 0 }))) : null),
    block('What a realm brings home in a minute, by resource', delivering.length ? 'Average of the living realms, games of 90 minutes or more.' : later,
      delivering.length ? lines('Delivered by resource and minute', delivering.map((_, i) => `${i * 5}`), resources.map(([name, colour], i) => ({
        name, colour, values: delivering.map((m) => m.log_delivered[i + 1] / m.log_delivered[0]),
      })), { words: 'minute of the game' }) : null),
    block('Idle Villagers, day by day', `Percent. ${ALIKE} Days with ${FEW} or more fully recorded games.`,
      lines('Idle share by day', days.map(dated), [{ name: 'Idle', colour: '--series-8', values: daily }], { words: 'day played', format: (v) => `${Math.round(v)}%` })),
    block('Villagers of one realm through a game', `Realms still alive, ${plural(slots[0]?.games ?? 0, 'game')} of 90 minutes or more, all days.`,
      lines('Villagers by minute', minutes, [{ name: 'Villagers', colour: '--series-1', values: slots.map((m) => (m.alive ? (m.units[villager] ?? 0) / m.alive : null)) }], { words: 'minute of the game' })),
    block('Villagers at minute 30, day by day', `Maps and rules changed between days. Days with fewer than ${FEW} games are left out.`,
      lines('Villagers at minute 30 by day', days.map(dated), [{ name: 'Villagers', colour: '--series-1', values: by.map((d) => (d.games >= FEW && d.villager_realms ? d.villagers / d.villager_realms : null)) }], { words: 'day played' })),
    block('What a realm has in store', `Average of the living realms, ${plural(logged[0]?.logs ?? 0, 'fully recorded game')} of 90 minutes or more.`,
      lines('Resources in store by minute', logged.map((_, i) => `${i * 5}`), resources.map(([name, colour], i) => ({ name, colour, values: stock(i + 1) })), { words: 'minute of the game' })),
    block('All that a realm brings home in a minute', 'The four resources together.',
      lines('Delivered by minute', logged.map((_, i) => `${i * 5}`), [{ name: 'Delivered', colour: '--series-2', values: stock(5) }], { words: 'minute of the game' })),
  ];
}

export function managers({ stats }) {
  const { games, realms, kinds } = stats.managers;
  const name = (r) => stats.kinds[r.kind].name;
  const rows = [...kinds].sort((a, b) => b.trained - a.trained);
  const [most] = rows;
  const words = (order) => order.replace(/^.* Settings$/, 'Change its settings')
    .replace('General Training', 'Choose what to train').replace('General Mix', 'Choose the army mix');
  if (!most) return [block('Managers', 'No fully recorded game yet.')];
  return [
    wide(block(`A game of 20 realms trains ${tidy(most.trained / games)} more ${name(most)}s`,
      `${plural(games, 'game')} with a full record, all days, whole games. Every realm is given a Steward at the start; this counts those trained on top.`,
      bars(rows.map((r) => ({
        name: name(r), value: r.trained / games,
        text: r.trained / games < 0.1 ? `${number(r.trained)} in all` : `${tidy(r.trained / games)} a game`, title: `${number(r.trained)} trained; ${percent(r.trainers, realms)} of realms ever trained one`,
      }))),
      h('p', { class: 'note' }, 'Managers that do not appear here were never seen.'))),
    ...rows.filter((r) => r.trainers / realms >= 0.01 || r.had / realms >= 0.01).map((r) => {
      const orders = Object.entries(r.orders).sort((a, b) => b[1] - a[1]).slice(0, 6);
      return wide(block(name(r), null,
        big([
          [percent(r.trainers, realms), 'of realms ever train one'],
          [tidy(r.trained / games), 'trained in a game of 20 realms'],
          [`${tidy(r.lived / r.made)} min`, 'one lives, at least'],
          [percent(r.lost, r.made), 'are killed'],
        ]),
        orders.length > 0 && h('h3', {}, 'What AIs tell it to do'),
        orders.length > 0 && bars(orders.map(([order, n]) => ({ name: words(order), value: n / games, text: `${tidy(n / games)} a game` })))));
    }),
    block('What managers order themselves', 'Not recorded yet: only the orders AIs give to them are.'),
  ];
}
