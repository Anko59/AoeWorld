// The final of a round: its best AIs against the game's old AI from the very same
// starting places. The tournament settles who is stronger; this repeats it.
import { OLD_AI, h, known, number, plural, seconds, section, table, when } from './dom.js';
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
    strong.length > 0 && [names(strong), are(strong), ` stronger than ${OLD_AI}`, everywhere && ', also from the poorest third of the starting places', '. '],
    open.length > 0 && [names(open), are(open), ' not proven stronger.'],
  );
}

function results(title, rows, data, measure) {
  const columns = [
    { title: 'AI', as: 'who', cell: (row) => [aiLink(data.byId.get(row.id) ?? row), h('small', {}, row.author)] },
    { title: measure || 'Result', n: true, as: 'fact', cell: (row) => h('b', {}, percent(row.own)) },
    { title: 'Old AI, same starts', n: true, as: 'fact', cell: (row) => percent(row.today) },
    { title: 'Lead in points', n: true, as: 'fact', cell: (row) => [h('b', {}, points(row.lead)), ` (${points(row.range[0])} to ${points(row.range[1])})`] },
    rows.some((row) => known(row.chance_first)) && { title: 'Chance to be the best', n: true, as: 'fact', cell: (row) => percent(row.chance_first) },
    { title: 'Stronger', as: 'fact', cell: (row) => (row.stronger_than_today ? 'yes' : 'not proven') },
  ].filter(Boolean);
  const starts = [...new Set(rows.map((row) => row.starts))].map(number).join(' or ');
  return rows.length > 0 && [h('h3', {}, `${title}: ${starts} for each AI`), table(columns, rows)];
}

const day = (iso) =>
  seconds(iso) && new Date(seconds(iso) * 1000).toLocaleString('en-GB', { day: 'numeric', month: 'long' });

/** Why the live rating names others: how many of its first three did not exist yet. */
function since(final, leaders) {
  const ended = seconds(final.ended);
  if (!ended || !leaders.length) return null;
  const newer = leaders.filter((ai) => seconds(ai.created) > ended).length;
  if (!newer) return null;
  return h(
    'p',
    {},
    leaders.length === 1
      ? 'The AI that leads the live rating now was written after this final.'
      : `Of the ${number(leaders.length)} AIs that lead the live rating now, ${newer === leaders.length ? 'all ' : ''}${number(newer)} ${newer === 1 ? 'was' : 'were'} written after this final.`,
  );
}

/** The final of this moment, until its result is there. */
export function runningFinal(data) {
  const { final } = data.status;
  if (!final?.round || data.finals.some((one) => one.round >= final.round)) return null;
  const due = seconds(final.result_by);
  const played = final.of_games ? `${number(final.games ?? 0)} of at most ${number(final.of_games)} games played` : null;
  return section(
    'A final is being played now',
    [due && (due > Date.now() / 1000 ? `Result by ${when(due)}` : 'The result is due'), played].filter(Boolean).join(', '),
    final.ais.length > 0 && h('div', { class: 'cast' }, final.ais.map((id) => aiLink(data.byId.get(id), id))),
  );
}

/** `leaders`: the first AIs of the live rating, for the newest final only. */
export function finalView(final, data, leaders = []) {
  const won = final.all_starts.some((row) => row.stronger_than_today);
  return section(
    [won ? `Winners of final ${final.round}` : `Final ${final.round}`, day(final.ended) && ` (${day(final.ended)})`],
    plural(final.games, 'game'),
    verdict(final),
    since(final, leaders),
    results('All starting places', final.all_starts, data, final.measure),
    results('The poorest third of them', final.worst_third_of_starts, data, final.measure),
    h(
      'details',
      {},
      h('summary', {}, 'How this final was decided, and what it does not show'),
      h(
        'dl',
        { class: 'terms' },
        [
          ['Who was in it', final.chosen],
          ['How it was decided', final.rule],
          ['What was changed on the way', final.changes.join(' ')],
          ['What it does not show', final.limits],
        ]
          .filter(([, text]) => text)
          .map(([label, text]) => h('div', {}, h('dt', {}, label), h('dd', {}, text))),
      ),
    ),
  );
}
