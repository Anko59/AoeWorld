// What the wars of a game add up to, what does the killing, and the records.
import { h, number, plural } from '../dom.js';
import { ALIKE, bars, big, block, dated, FEW, lines, tidy, wide } from './parts.js';
import { added } from './units.js';

export function war({ stats, days, by, total }) {
  const games = total((d) => d.games);
  const logs = total((d) => d.logs);
  const per = (field) => by.map((d) => (d.logs >= FEW ? d[field] / d.logs : null));
  const each = (field) => {
    if (!logs) return '–';
    const n = total((d) => d[field]) / logs;
    return n > 0 && n < 0.1 ? 'under 0.1' : tidy(n);
  };
  const line = (title, values, colour, note) => block(title, note,
    lines(title, days.map(dated), [{ name: title, colour, values }], { words: 'day played' }));
  const killers = [...added(by.map((d) => d.log_killed_by))].sort((a, b) => b[1] - a[1]);
  const dead = killers.reduce((n, [, k]) => n + k, 0);
  const jump = stats.jump;
  const taken = jump && [jump.before, jump.same, jump.new].every((t) => t.logs >= FEW)
    && ` New maps came with the build of ${dated(stats.versions.at(-1).from.slice(0, 10))}: a game saw ${tidy(jump.before.towns / jump.before.logs)} taken on a map before it, ${tidy(jump.same.towns / jump.same.logs)} on those maps since, ${tidy(jump.new.towns / jump.new.logs)} on the new ones. Thin evidence: only ${plural(jump.maps, 'map')} played on both builds, with ${jump.before.logs}, ${jump.same.logs} and ${jump.new.logs} recorded games.`;
  return [
    wide(block(logs ? `Town Centers change hands ${each('log_towns')} times in the first hour` : 'War', `The first hour of a game of 20 realms. ${plural(games, 'game')} for the killed, ${plural(logs, 'game')} with a full record for the rest.`,
      big([
        [tidy(total((d) => d.kills) / games), 'units killed'],
        [each('log_towns'), 'times a Town Center is taken'],
        [each('log_razed'), 'buildings destroyed'],
        [each('log_changed'), 'units that go over to their conqueror'],
        [each('log_monks'), 'units converted by monks'],
      ]))),
    line('Units killed in the first hour, day by day', by.map((d) => (d.games >= FEW ? d.kills / d.games : null)), '--series-8', ALIKE),
    line('Town Centers taken in the first hour, day by day', per('log_towns'), '--series-2', `${ALIKE} Days with ${FEW} or more fully recorded games.${taken || ''}`),
    line('Buildings destroyed in the first hour, day by day', per('log_razed'), '--series-4', `${ALIKE} Days with ${FEW} or more fully recorded games.`),
    block('What does the killing', `Share of all kills in ${plural(logs, 'game')}, whole games.`,
      bars(killers.slice(0, 10).map(([kind, n]) => ({ name: stats.kinds[kind].name, value: n / dead, text: `${Math.round((100 * n) / dead)}%` })))),
    block('Records', 'Of all ranked games, whole games.',
      h('ul', { class: 'tiles' }, stats.records.map((r) => h('li', {},
        h('strong', {}, number(r.value)), h('span', {}, r.what),
        h('small', {}, [r.civ, r.ai, r.map, dated(stats.days[r.day])].filter(Boolean).join(' · ')))))),
  ];
}
