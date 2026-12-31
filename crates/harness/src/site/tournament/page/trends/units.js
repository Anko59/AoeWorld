// How many units are trained and which, day by day and through a game; ships apart.
import { h, plural } from '../dom.js';
import { ALIKE, bars, big, block, COLOURS, dated, FEW, lines, percent, sum, tidy, wide } from './parts.js';

export const GROUPS = [['land', 'Soldiers on foot and horse'], ['siege', 'Siege weapons'], ['villager', 'Villagers'], ['manager', 'Managers']];
const STEP = 5;

const share = (part, name) => (part >= 0.5 ? `Most soldiers trained are ${name}s` : `One soldier in ${Math.round(1 / part)} is a ${name}`);

/** `{kind: n}` of several, added. */
export function added(maps) {
  const all = new Map();
  for (const map of maps) for (const [kind, n] of Object.entries(map)) all.set(+kind, (all.get(+kind) ?? 0) + n);
  return all;
}

export const rowsOf = (stats, counts, group, per, most = 8) => [...counts]
  .filter(([kind]) => stats.kinds[kind].group === group)
  .sort((a, b) => b[1] - a[1]).slice(0, most)
  .map(([kind, n]) => ({ name: stats.kinds[kind].name, value: n / per, kind }));

const colour = (rows) => rows.map((r, i) => ({ ...r, colour: COLOURS[i] }));

export function units({ stats, days, by, total }) {
  const logs = total((d) => d.logs);
  const water = total((d) => d.water_logs);
  const trained = added(by.map((d) => d.log_trained));
  const fielded = added(by.map((d) => d.fielded));
  const games = total((d) => d.games);
  const soldiers = [...trained].filter(([k]) => ['land', 'siege'].includes(stats.kinds[k].group));
  const all = sum(soldiers, ([, n]) => n);
  const [first] = soldiers.sort((a, b) => b[1] - a[1]);
  const army = colour(rowsOf(stats, fielded, 'land', games, 6));
  const minutes = stats.by_minute.map((_, i) => `${i * STEP}`);
  const ships = added(by.map((d) => d.log_water_trained));
  const shipRows = rowsOf(stats, ships, 'ship', water || 1, 12);
  const war = sum(shipRows.filter((r) => !['Fishing Ship', 'Transport Ship', 'Trade Cog'].includes(r.name)), (r) => r.value);
  const fishing = shipRows.find((r) => r.name === 'Fishing Ship')?.value ?? 0;
  return [
    first && wide(block(share(first[1] / all, stats.kinds[first[0]].name), `First hour of ${plural(logs, 'game')} with a full record.`,
      big([
        [percent(first[1], all), `of soldiers trained are ${stats.kinds[first[0]].name}`],
        [tidy(all / logs), 'soldiers trained in the first hour, all 20 realms'],
      ]))),
    block('What is trained in the first hour', `Average of ${plural(logs, 'game')} with a full record.`,
      ...GROUPS.flatMap(([group, title]) => {
        const rows = rowsOf(stats, trained, group, logs, group === 'land' ? 10 : 6).filter((r) => r.value >= 0.1);
        return rows.length ? [h('h3', {}, title), bars(rows)] : [];
      })),
    block('Which soldiers fill the armies, day by day', `The most alive at one time in a game, all realms together, averaged over each day's games. ${ALIKE} Days with fewer than ${FEW} games are left out.`,
      lines('Most units standing by day', days.map(dated), army.map((a) => ({
        name: a.name, colour: a.colour,
        values: by.map((d) => (d.games >= FEW ? (d.fielded[a.kind] ?? 0) / d.games : null)),
      })), { words: 'day played' })),
    block('The army through a game', `Soldiers alive at each minute, all realms together. ${plural(stats.by_minute[0]?.games ?? 0, 'game')} of 90 minutes or more, all days.`,
      lines('Units alive by minute', minutes, army.map((a) => ({
        name: a.name, colour: a.colour,
        values: stats.by_minute.map((m) => (m.games ? (m.units[a.kind] ?? 0) / m.games : null)),
      })), { words: 'minute of the game' })),
    water > 0 && block(war < 1 ? 'There is no war at sea' : 'Ships', `Ships trained in the first hour on a map with water, average of ${plural(water, 'game')}.`,
      big([[tidy(fishing), 'Fishing Ships a game'], [tidy(war), 'warships a game']]),
      bars(shipRows)),
  ].filter(Boolean);
}
