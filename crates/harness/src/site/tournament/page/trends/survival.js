// How many realms are left at each minute, how long one lives, how fast it advances.
import { h, plural } from '../dom.js';
import { ALIKE, bars, big, block, COLOURS, dated, FEW, lines, percent, tidy, wide } from './parts.js';

export function survival({ stats, days, by, total }) {
  const games = total((d) => d.games);
  const slots = stats.by_minute.filter((m) => m.games >= 10);
  const perDay = (of) => by.map((d) => (d.games >= FEW ? of(d) : null));
  const aged = [0, 1, 2].map((i) => ({ n: total((d) => d.aged[i]), at: total((d) => d.age_minutes[i]) }));
  const realms = total((d) => d.realms);
  const led = total((d) => d.led_of);
  const lengths = [...new Set(by.flatMap((d) => Object.keys(d.ends)))].map(Number)
    .filter((n) => by.some((d) => (d.ends[n]?.[0] ?? 0) >= FEW)).sort((a, b) => a - b);
  // The same contest only within one build of the game.
  const builds = stats.versions.filter((v) => v.games >= FEW);
  // Nothing is said of the newest build before it has games enough.
  const [before, now] = stats.versions.slice(-2);
  const built = (v) => `From ${new Date(v.from).toLocaleString('en-GB', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })}`;
  const jump = stats.jump;
  // Said only with games enough on each side.
  const maps = jump && [jump.before, jump.same, jump.new].every((t) => t.games >= FEW)
    && `Over all days: new maps came with the build of ${dated(jump.from.slice(0, 10))}. On maps the build before also played, ${tidy(jump.same.alive / jump.same.games)} realms are left after an hour (${tidy(jump.before.alive / jump.before.games)} before it); on the new maps, ${tidy(jump.new.alive / jump.new.games)}. Thin evidence: only ${plural(jump.maps, 'map')} played on both builds, with ${jump.before.games} games before, ${jump.same.games} since, and ${jump.new.games} on new maps.`;
  return [
    now?.games >= FEW && before.games >= FEW && wide(block(`Since the newest version of the game, ${tidy(now.alive / now.games)} realms are left after an hour, before it ${tidy(before.alive / before.games)}`,
      'Realms alive after one hour, by build of the game. A new build changes the rules, and other maps and AIs played too.',
      maps && h('p', { class: 'note' }, maps),
      bars(builds.map((v) => ({ name: built(v), value: v.alive / v.games, text: `${tidy(v.alive / v.games)} realms, ${plural(v.games, 'game')}` })), { max: 20 }))),
    wide(block(`${tidy(total((d) => d.alive) / games)} of 20 realms are still there after an hour`,
      `${plural(games, 'ranked game')}.`,
      big([
        [`${tidy(total((d) => d.lived) / realms)} min`, 'of the first hour, the average realm lives'],
        led > 0 && [`${total((d) => d.led)} of ${led}`, 'games with a winner were won by the leader at minute 30'],
      ]))),
    block('Realms alive at each minute', `${plural(slots[0]?.games ?? 0, 'game')} of 90 minutes or more, all days.`,
      lines('Realms alive by minute', slots.map((_, i) => `${i * 5}`), [{ name: 'Realms alive', colour: '--series-1', values: slots.map((m) => m.alive / m.games) }], { words: 'minute of the game' })),
    block('Alive after an hour, day by day', `${ALIKE} Days with fewer than ${FEW} games are left out.`,
      lines('Realms alive after an hour by day', days.map(dated), [{ name: 'Alive after an hour', colour: '--series-1', values: perDay((d) => d.alive / d.games) }], { words: 'day played' })),
    block('Alive at the end, day by day', 'One line for each length a game ran, as 60, 90 or 150 minutes: a longer one ends with fewer realms.',
      lines('Realms alive at the end by day and length of game', days.map(dated), lengths.map((n, i) => ({
        name: `${n} minutes`, colour: COLOURS[i],
        values: by.map((d) => ((d.ends[n]?.[0] ?? 0) >= FEW ? d.ends[n][1] / d.ends[n][0] : null)),
      })), { words: 'day played' })),
    block('Minutes of the first hour a realm lives, day by day', `${ALIKE}`,
      lines('Average minutes lived by day', days.map(dated), [{ name: 'Minutes', colour: '--series-2', values: perDay((d) => d.lived / d.realms) }], { words: 'day played', zoomed: true })),
    block('Who reaches which age within an hour', 'Share of all realms, and the average minute they get there.',
      bars(['Feudal Age', 'Castle Age', 'Imperial Age'].map((name, i) => ({
        name, value: aged[i].n / realms,
        text: `${percent(aged[i].n, realms)}${aged[i].n ? `, minute ${Math.round(aged[i].at / aged[i].n)}` : ''}`,
      })), { max: 1 })),
    block('What is researched first', 'Share of the realms that researched anything, over every fully recorded game of all days.',
      bars(Object.entries(stats.first_research).filter(([, n]) => n >= 0.005 * Object.values(stats.first_research).reduce((a, b) => a + b, 0))
        .sort((a, b) => b[1] - a[1]).slice(0, 8)
        .map(([name, n]) => ({ name, value: n, text: percent(n, Object.values(stats.first_research).reduce((a, b) => a + b, 0)) })))),
  ].filter(Boolean);
}
