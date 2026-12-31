// Which civilisation does best, and whether the AIs use what theirs brings.
import { h, number, plural } from '../dom.js';
import { around, bars, big, block, COLOURS, dated, FEW, lines, percent, sum, wide } from './parts.js';

/** Fewer seats than this say too little: the row is grey. */
const ENOUGH = 60;

// Rows of `[day, seats, wins, rivals beaten, rivals met, rivals expected]`.
function total(rows) {
  const [, seats, , beaten, met, expected] = rows.reduce((all, row) => all.map((v, i) => v + row[i]), [0, 0, 0, 0, 0, 0]);
  return { seats, raw: beaten / met, fair: 0.5 + (beaten - expected) / met };
}

function ranking({ stats, since }) {
  return stats.civs.map((civ) => {
    const counted = civ.days.filter((row) => row[0] >= since);
    return counted.length ? { name: civ.name, counted, ...total(counted) } : null;
  }).filter(Boolean).sort((a, b) => (b.seats >= ENOUGH) - (a.seats >= ENOUGH) || b.fair - a.fair);
}

// The civilisations of the line chart, each keeping its colour; null until the reader picks.
let picked = null;

function course({ since, days, redraw }, rows) {
  // With few civilisations the best three and the worst three are partly the same.
  const ends = new Set([...rows.slice(0, 3), ...rows.filter((r) => r.seats >= ENOUGH).slice(-3)]);
  const chosen = picked ?? [...ends]
    .map((r, i) => [r.name, COLOURS[i]]);
  const change = (next) => { picked = next; redraw(); };
  const free = COLOURS.slice(0, 6).filter((c) => !chosen.some(([, used]) => used === c));
  const series = chosen.map(([name, colour]) => {
    const civ = rows.find((r) => r.name === name);
    // Each point is three days together: one day of one civilisation is too few games to read.
    const values = days.map((_, i) => {
      const near = civ?.counted.filter((r) => r[0] <= since + i && r[0] > since + i - 3 && r[0] >= since) ?? [];
      const here = civ?.counted.some((r) => r[0] === since + i);
      const all = near.length ? total(near) : null;
      return here && all.seats >= ENOUGH / 6 ? 100 * all.fair : null;
    });
    return { name, colour, values };
  });
  return [
    h('p', { class: 'picked' }, chosen.map(([name, colour]) =>
      h('button', { type: 'button', title: `Take ${name} off the chart`, onclick: () => change(chosen.filter(([n]) => n !== name)) },
        h('i', { class: 'swatch', style: `background:var(${colour})` }), `${name} ×`)),
      h('select', { 'aria-label': 'Add a civilisation', disabled: !free.length, onchange: (e) => change([...chosen, [e.target.value, free[0]]]) },
        h('option', { value: '' }, free.length ? 'Add a civilisation' : 'Take one off to add another'),
        rows.filter((r) => !chosen.some(([n]) => n === r.name)).map((r) => r.name).sort().map((name) => h('option', { value: name }, name)))),
    lines('Share of rivals beaten by day, by civilisation', days.map(dated), series, { words: 'day played', zoomed: true, format: (v) => `${Math.round(v)}%` }),
  ];
}

export function civs(view) {
  const { stats, since, days, total: all } = view;
  const rows = ranking(view);
  const solid = rows.filter((r) => r.seats >= ENOUGH);
  const games = all((d) => d.civ_games);
  const left = all((d) => d.plain_games);
  const note = left > 0 && wide(h('p', { class: 'note' }, `${plural(left, 'ranked game')} since 29 December had no civilisations, by our mistake. They are left out here.`));
  const pct = (x) => `${Math.round(100 * x)}%`;
  const shown = solid.length ? solid : rows;
  const [best, worst] = [shown[0], shown.at(-1)];
  const ais = stats.ais.map((ai) => {
    const counted = ai.days.filter((row) => row[0] >= since);
    return { name: ai.name, seats: sum(counted, (r) => r[1]), soldiers: sum(counted, (r) => r[2]), own: sum(counted, (r) => r[3]) };
  }).filter((ai) => ai.seats >= 20 && ai.soldiers);
  const soldiers = sum(stats.ais.flatMap((a) => a.days.filter((r) => r[0] >= since)), (r) => r[2]);
  const own = sum(stats.ais.flatMap((a) => a.days.filter((r) => r[0] >= since)), (r) => r[3]);
  const daily = days.map((_, i) => {
    const counted = stats.ais.flatMap((a) => a.days.filter((r) => r[0] === since + i));
    const n = sum(counted, (r) => r[2]);
    return n && sum(counted, (r) => r[1]) >= FEW * 20 ? (100 * sum(counted, (r) => r[3])) / n : null;
  });
  if (!best) return [note, block('No game with civilisations in these days')];
  return [
    note,
    wide(block(`${best.name} do best, ${worst.name} worst`, `${plural(games, 'ranked game')}. A game rarely has one winner, so this counts the other realms each one outlasted.`,
      big([
        [pct(best.fair), `of rivals beaten: ${best.name}`],
        [pct(worst.fair), `of rivals beaten: ${worst.name}`],
        [percent(own, soldiers), 'of all soldiers are units only that civilisation has'],
      ]))),
    wide(block('How they did over the days', 'Percent of rivals beaten, the AI\'s strength taken out. Each point is that day and the two before. Days without civilisations are empty.',
      ...course(view, rows))),
    block('Every civilisation', 'Share of rivals beaten, with the strength of the AI playing it taken out. From the middle line: 50%, what was expected. Grey: too few games.',
      around(rows.map((r) => ({
        name: r.name, value: r.fair, text: pct(r.fair), muted: r.seats < ENOUGH, title: `${number(r.seats)} realms, ${pct(r.raw)} before the correction`,
      })))),
    block('Do the AIs use their civilisation?', `Units only that civilisation has, as a share of each AI's soldiers. ${plural(games, 'game')}; AIs with 20 realms or more.`,
      h('h3', {}, 'The AIs that use it most'),
      bars(ais.sort((a, b) => b.own / b.soldiers - a.own / a.soldiers).slice(0, 15).map((a) => ({
        name: a.name, value: a.own / a.soldiers, text: percent(a.own, a.soldiers), title: `${number(a.seats)} realms`,
      }))),
      h('p', { class: 'note' }, `${number(ais.filter((a) => a.own / a.soldiers < 0.01).length)} of ${plural(ais.length, 'AI')} have less than 1% of their soldiers from their civilisation.`),
      h('h3', {}, 'All AIs together, day by day'),
      lines('Share of soldiers from the civilisation by day', days.map(dated), [{ name: 'Own units', colour: '--series-1', values: daily }], { words: 'day played', format: (v) => `${v.toFixed(1)}%` }),
      h('p', { class: 'note' }, `In percent. Days with fewer than ${FEW} games are left out.`)),
  ].filter(Boolean);
}
