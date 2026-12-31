// Where on a map it is good to start: the land coloured by how realms starting there do.
import { h, plural, s } from '../dom.js';
import { bars, block, dated, FEW, lines, percent, wide } from './parts.js';

const REACH = 4; // steps of colour each side of one half
const STEP = 0.05; // of rivals beaten a step stands for
const BANDS = [['By the edge', 0.1], ['A little inland', 0.2], ['Further in', 0.3], ['In the middle', 1]];

function colour(level) {
  const hue = level >= 0 ? '--series-1' : '--series-8';
  return `color-mix(in oklab, var(${hue}) ${Math.round((100 * Math.abs(level)) / REACH)}%, var(--context))`;
}

// The starts of a map with what was done from each since the chosen day.
const starts = (place, since) => place.starts.map(({ at, days }) => {
  const rows = days.filter((r) => r[0] >= since);
  const beaten = rows.reduce((n, r) => n + r[3], 0);
  const met = rows.reduce((n, r) => n + r[4], 0);
  return met ? { at, rows, beaten, met, edge: Math.min(at[0], at[1], place.side - at[0], place.side - at[1]) / place.side } : null;
}).filter(Boolean);

// Every game seats twenty realms, so the seats of a map's starts count its games in the chosen days.
const played = (found) => Math.round(found.reduce((n, f) => n + f.rows.reduce((m, r) => m + r[1], 0), 0) / 20);

function map(place, found) {
  const cells = place.water.length;
  const spots = found.map((f) => ({ x: (f.at[0] * cells) / place.side, y: (f.at[1] * cells) / place.side, share: f.beaten / f.met }));
  // Every patch of land takes the shares of the starts around it, the nearest counting by far the most.
  const level = (x, y) => {
    let sum = 0;
    let weight = 0;
    for (const spot of spots) {
      const near = 1 / (((spot.x - x) ** 2 + (spot.y - y) ** 2 + 4) ** 2);
      sum += spot.share * near;
      weight += near;
    }
    return Math.max(-REACH, Math.min(REACH, Math.round((sum / weight - 0.5) / STEP)));
  };
  const land = [];
  place.water.forEach((row, y) => {
    let from = 0;
    let now = null;
    for (let x = 0; x <= cells; x += 1) {
      const next = x < cells && row[x] === '0' ? level(x + 0.5, y + 0.5) : null;
      if (next === now) continue;
      if (now !== null) land.push(s('rect', { x: from, y, width: x - from + 0.02, height: 1.02, style: `fill:${colour(now)}` }));
      from = x;
      now = next;
    }
  });
  return h('figure', {}, h('h3', {}, place.name),
    s('svg', { viewBox: `0 0 ${cells} ${cells}`, class: 'land', role: 'img', 'aria-label': `How starts do on ${place.name}` },
      s('rect', { x: 0, y: 0, width: cells, height: cells, class: 'sea' }), land),
    h('p', { class: 'quiet' }, `${plural(played(found), 'game')}`));
}

export function places({ stats, since, days }) {
  const all = stats.places.map((p) => [p, starts(p, since)]).filter(([, f]) => f.length)
    .sort((a, b) => played(b[1]) - played(a[1]));
  const every = all.flatMap(([, found]) => found);
  const share = (list) => {
    const met = list.reduce((n, f) => n + f.met, 0);
    return met ? list.reduce((n, f) => n + f.beaten, 0) / met : null;
  };
  const bands = BANDS.map(([name, to], i) => [name, share(every.filter((f) => f.edge < to && f.edge >= (BANDS[i - 1]?.[1] ?? 0)))]);
  const better = all.filter(([, found]) => share(found.filter((f) => f.edge < 0.2)) > share(found.filter((f) => f.edge >= 0.2))).length;
  const daily = (edge) => days.map((_, i) => {
    const rows = every.filter((f) => f.edge < 0.2 === edge).flatMap((f) => f.rows.filter((r) => r[0] === since + i));
    const realms = rows.reduce((n, r) => n + r[1], 0);
    return realms >= FEW * 5 ? (100 * rows.reduce((n, r) => n + r[3], 0)) / rows.reduce((n, r) => n + r[4], 0) : null;
  });
  const placed = all.reduce((n, [, found]) => n + played(found), 0);
  const [edge, , , middle] = bands.map(([, v]) => v);
  return [
    wide(block(middle !== null && edge > middle ? 'Starting at the edge of the map beats starting in the middle' : 'Where it is good to start',
      `Rivals beaten by where a realm starts. Starts within a fifth of the map\u2019s width of its edge did better than the others on ${better} of ${all.length} maps. ${plural(placed, 'ranked game')} with known start places.`,
      bars(bands.filter(([, v]) => v !== null).map(([name, v]) => ({ name, value: v, text: percent(v, 1) })), { max: 1 }))),
    wide(block('Edge against inland, day by day', 'Percent of rivals beaten. By the edge: within a fifth of the map\u2019s width of it.',
      lines('Rivals beaten by day, edge and inland', days.map(dated), [
        { name: 'By the edge', colour: '--series-1', values: daily(true) },
        { name: 'Inland', colour: '--series-2', values: daily(false) },
      ], { words: 'day played', zoomed: true, format: (v) => `${Math.round(v)}%` }))),
    wide(block('Map by map', `At most ${Math.max(0, ...all.map(([, found]) => played(found)))} games a map have known start places so far: a hint, not proof. The sea is left blue-grey.`,
      h('ul', { class: 'legend' }, [[4, '70% of rivals beaten or more'], [2, '60%'], [0, 'half'], [-2, '40%'], [-4, '30% or less']].map(([level, words]) =>
        h('li', {}, h('i', { class: 'swatch', style: `background:${colour(level)}` }), words))),
      h('div', { class: 'maps' }, all.map(([place, found]) => map(place, found))))),
  ];
}
