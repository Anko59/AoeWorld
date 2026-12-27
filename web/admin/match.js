// The match as the displays read it: realms and their measures through time.
import { clamp, clock, inked, light, sum } from './dom.js';

/** Colours of the strongest, apart for eyes that confuse red and green; the game gives the others theirs. */
const LEADERS = ['#a8322a', '#2f7d6b', '#c78a12', '#7b4a9c', '#c4622d', '#4f7f1f', '#b0417a', '#6b4a2a', '#4a6f8f', '#8f7d1a'];

export function readMatch(data) {
  const { series, realms, n, warStep = 5 } = data;
  const last = n - 1;
  const order = [...realms].filter(realm => !realm.you).sort((a, b) => series.tiles[b.id][last] - series.tiles[a.id][last]);
  order.forEach((realm, i) => { realm.colour ??= LEADERS[i] ?? `hsl(${(realm.id * 137.5) % 360} 34% 42%)`; });
  for (const realm of realms) if (realm.you) realm.colour ??= '#2f62d8';
  for (const realm of realms) Object.assign(realm, { light: light(realm.colour), ink: inked(realm.colour) });
  const of = (name, realm, at) => series[name][realm.id][at] ?? 0;
  const world = name => Array.from({ length: n }, (_, i) => sum(series[name].map(values => values[i])));
  const best = (name, at, count) => [...realms].sort((a, b) => of(name, b, at) - of(name, a, at)).slice(0, count);
  /** The step where a game that was loaded without its record began to be recorded; nothing for a whole record. */
  const since = data.events?.find(event => event.before)?.at;
  const sinceWhen = since === undefined ? 'since the start' : `since ${clock(since * data.minutes)}`;
  /** Killed or lost since the record began, so that both can be compared. */
  const fought = (name, realm, at) => {
    if (since === undefined) return of(name, realm, at);
    const low = Math.floor(since), [here, next] = [of(name, realm, low), of(name, realm, Math.min(last, low + 1))];
    return at < since ? 0 : Math.max(0, of(name, realm, at) - here - (next - here) * (since - low));
  };
  /** Why no war is shown at a moment. */
  const peace = at => (since !== undefined && at < since ? `Who killed whom is only recorded ${sinceWhen}.` : 'Nobody has killed anybody yet.');
  /** When each fallen realm gave up, or lost its last man. */
  const falls = realms.flatMap(realm => {
    const told = data.events?.find(event => ['defeat', 'kingdom'].includes(event.kind) && event.id === realm.id);
    const alone = series.pop[realm.id].findLastIndex(value => value > 0) + 1;
    // Fallen before the record began: its people tell when, the event only that it was no later.
    if (told?.before && alone > 0 && alone <= Math.round(told.at)) return [{ realm, at: alone }];
    if (told) return [{ realm, at: Math.min(last, Math.round(told.at)), by: realms[told.by] }];
    const pop = series.pop[realm.id];
    if (realm.alive || pop[last] > 0) return [];
    return [{ realm, at: alone }];
  });
  /** Wars: both directions of a pair in one, with the dead of each ten minutes. */
  const wars = new Map();
  for (const [a, b, , steps] of data.war) {
    const key = a < b ? `${a}-${b}` : `${b}-${a}`;
    const war = wars.get(key) ?? { a: realms[Math.min(a, b)], b: realms[Math.max(a, b)], byA: [], byB: [] };
    war[a < b ? 'byA' : 'byB'] = steps;
    wars.set(key, war);
  }
  const until = (steps, at) => sum(steps.filter(([step]) => step * warStep <= at).map(([, dead]) => dead));
  const warsAt = at => [...wars.values()].map(war => ({ ...war, killsA: until(war.byA, at), killsB: until(war.byB, at) }))
    .filter(war => war.killsA + war.killsB).sort((x, y) => y.killsA + y.killsB - x.killsA - x.killsB);
  /** Who held each province at a moment: replayed from the changes, or as it stands where they were not recorded. */
  const holdersAt = at => {
    if (!data.land) return data.holders ?? {};
    const holders = {};
    for (const [when, province, holder] of data.land) {
      if (when > at + 0.5) break;
      holders[province] = holder;
    }
    return holders;
  };
  /** How many steps before `at` make so many minutes, at least one: a step is short in a young match. */
  const back = (minutes, at) => clamp(Math.round(minutes / data.minutes), 1, Math.max(1, at));
  /** The one who asks; where only computer players play, the largest realm. */
  const you = realms.find(realm => realm.you) ?? best('tiles', last, 1)[0];
  return { ...data, warStep, last, of, world, best, back, since, sinceWhen, fought, peace, falls, warsAt, holdersAt, you };
}
