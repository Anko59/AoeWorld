// How far the realms have come, and what their villagers do, through the match.
import { areaChart } from '../charts/areas.js';

const AGES = [['Dark', '#5c4a3a'], ['Feudal', '#8a6a3c'], ['Castle', '#b98d3e'], ['Imperial', '#e0bf62']];
const WORK = [['Food', '#b04a38'], ['Wood', '#7d5a33'], ['Gold', '#d3a01f'], ['Stone', '#7f8890'], ['Building', '#5f7d4a'], ['Idle', '#2c1a10'], ['Other', '#b9a988']];

/** How many standing realms are in each age. */
export function agesChart(match, at, width, height) {
  const fell = new Map(match.falls.map(fall => [fall.realm.id, fall.at]));
  const counts = Array.from({ length: match.last + 1 }, () => [0, 0, 0, 0]);
  for (const { id } of match.realms) {
    const own = match.events.filter(event => event.kind === 'age' && event.id === id);
    const until = Math.min(match.last + 1, fell.get(id) ?? Infinity);
    for (let step = 0, age = 0; step < until; step += 1) {
      while (own.length && own[0].at <= step + 0.5) age = Math.max(age, own.shift().age);
      counts[step][age] += 1;
    }
  }
  return areaChart(AGES.map(([name, colour], age) => ({ name, colour, values: counts.map(count => count[age]) })), { width, height, minutes: match.minutes, at, label: 118, max: match.realms.length, from: Math.round(match.since ?? 0), counts: true });
}

/** Villagers of all realms by what they do. */
export function workChart(match, at, width, height) {
  let row = 0;
  // The first minute of a game has no record of its own; a longer gap is one.
  const first = match.work[0]?.at ?? 0, from = first * match.minutes > 2 ? Math.round(first) : 0;
  const steps = Array.from({ length: match.last + 1 }, (_, step) => {
    while (row + 1 < match.work.length && match.work[row + 1].at <= step + 0.5) row += 1;
    return match.work[row]?.work ?? Array(WORK.length).fill(0);
  });
  return areaChart(WORK.map(([name, colour], kind) => ({ name, colour, values: steps.map(work => work[kind]) })), { width, height, minutes: match.minutes, at, label: 118, from, counts: true });
}
