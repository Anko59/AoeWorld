// The match as the displays read it: realms and their measures through time.
import { sum } from './dom.js';

/** Colours of the strongest, apart for eyes that confuse red and green; the game gives the others theirs. */
const LEADERS = ['#a8322a', '#2f7d6b', '#c78a12', '#7b4a9c', '#c4622d', '#4f7f1f', '#b0417a', '#6b4a2a', '#4a6f8f', '#8f7d1a'];

export function readMatch(data) {
  const { series, realms, n } = data;
  const last = n - 1;
  const order = [...realms].filter(realm => !realm.you).sort((a, b) => series.tiles[b.id][last] - series.tiles[a.id][last]);
  order.forEach((realm, i) => { realm.colour = LEADERS[i] ?? `hsl(${(realm.id * 137.5) % 360} 34% 42%)`; });
  for (const realm of realms) if (realm.you) realm.colour = '#2f62d8';
  const of = (name, realm, at) => series[name][realm.id][at] ?? 0;
  const world = name => Array.from({ length: n }, (_, i) => sum(series[name].map(values => values[i])));
  const best = (name, at, count) => [...realms].sort((a, b) => of(name, b, at) - of(name, a, at)).slice(0, count);
  /** When each fallen realm lost its last man. */
  const falls = realms.flatMap(realm => {
    const pop = series.pop[realm.id];
    if (realm.alive || pop[last] > 0) return [];
    return [{ realm, at: pop.findLastIndex(value => value > 0) + 1 }];
  });
  /** Wars: both directions of a pair in one, with the dead of each ten minutes. */
  const wars = new Map();
  for (const [a, b, , steps] of data.war) {
    const key = a < b ? `${a}-${b}` : `${b}-${a}`;
    const war = wars.get(key) ?? { a: realms[Math.min(a, b)], b: realms[Math.max(a, b)], byA: [], byB: [] };
    war[a < b ? 'byA' : 'byB'] = steps;
    wars.set(key, war);
  }
  const until = (steps, at) => sum(steps.filter(([step]) => step * 5 <= at).map(([, dead]) => dead));
  const warsAt = at => [...wars.values()].map(war => ({ ...war, killsA: until(war.byA, at), killsB: until(war.byB, at) }))
    .filter(war => war.killsA + war.killsB).sort((x, y) => y.killsA + y.killsB - x.killsA - x.killsB);
  return { ...data, last, of, world, best, falls, warsAt, you: realms.find(realm => realm.you) };
}
