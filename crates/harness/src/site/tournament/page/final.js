// The final of a round: its best AIs against today's AI from the very same
// starting places. The tournament settles who is stronger; this repeats it.
import { h, number, plural, seconds, section, table, when } from './dom.js';
import { aiLink } from './shields.js';

const percent = (part) => `${(100 * part).toFixed(1)}%`;
const points = (part) => {
  const text = Math.abs(100 * part).toFixed(1);
  if (Number(text) === 0) return text;
  return `${part > 0 ? '+' : '−'}${text}`;
};
const link = (row) => h('b', {}, h('a', { href: `#/ai/${encodeURIComponent(row.id)}` }, row.name));

/** `a, b and c`, each a link. */
const names = (rows) =>
  rows.map((row, i) => [i > 0 && (i === rows.length - 1 ? ' and ' : ', '), link(row)]);

function verdict(final) {
  const strong = final.all_starts.filter((row) => row.stronger_than_today);
  const open = final.all_starts.filter((row) => !row.stronger_than_today);
  const poor = new Set(final.worst_third_of_starts.filter((row) => row.stronger_than_today).map((row) => row.id));
  const everywhere = strong.length > 0 && strong.every((row) => poor.has(row.id));
  const are = (rows) => (rows.length === 1 ? ' is' : ' are');
  return h(
    'p',
    { class: 'idea' },
    strong.length > 0 && [names(strong), are(strong), ' stronger than today’s AI', everywhere && ', also from the poorest third of the starting places', '. '],
    open.length > 0 && [names(open), are(open), ' not proven stronger.'],
  );
}

function results(title, rows, data) {
  const columns = [
    { title: 'AI', as: 'who', cell: (row) => [aiLink(data.byId.get(row.id) ?? row), h('small', {}, row.author)] },
    { title: 'Realms outlasted', n: true, as: 'fact', cell: (row) => h('b', {}, percent(row.outlasts)) },
    { title: 'Today’s AI, same starts', n: true, as: 'fact', cell: (row) => percent(row.today_outlasts) },
    { title: 'Lead in points', n: true, as: 'fact', cell: (row) => [h('b', {}, points(row.lead)), ` (${points(row.range[0])} to ${points(row.range[1])})`] },
    { title: 'Stronger', as: 'fact', cell: (row) => (row.stronger_than_today ? 'yes' : 'not proven') },
  ];
  const starts = [...new Set(rows.map((row) => row.starts))].map(number).join(' or ');
  return rows.length > 0 && [h('h3', {}, `${title}: ${starts} for each AI`), table(columns, rows)];
}

export function finalView(final, data) {
  return section(
    `Final of round ${final.round}`,
    [plural(final.games, 'game'), seconds(final.ended) && `ended ${when(seconds(final.ended))}`].filter(Boolean).join(', '),
    verdict(final),
    results('All starting places', final.all_starts, data),
    results('The poorest third of them', final.worst_third_of_starts, data),
    h(
      'dl',
      { class: 'terms' },
      [
        ['Who was in it', final.chosen],
        ['How it was decided', final.rule],
        ['What it does not show', final.limits],
      ]
        .filter(([, text]) => text)
        .map(([label, text]) => h('div', {}, h('dt', {}, label), h('dd', {}, text))),
    ),
  );
}
