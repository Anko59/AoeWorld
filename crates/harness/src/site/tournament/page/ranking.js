// The ranking: who leads and how sure that is, ratings over time, every AI,
// and strength against decision cost.
import { costChart, strip, timeChart } from './charts.js';
import { FITNESS, OLD_AI, anyone, empty, h, isGameAi, known, load, margin, micros, number, plural, seconds, section, share, sure, table, when } from './dom.js';
import { finalView, runningFinal } from './final.js';
import { videoCards } from './games.js';
import { aiLink, colour, legend } from './shields.js';

const NAMED = 5;
/** The moment from which every rating is on the new scale, for the charts over time. */
export const regraded = (data) => data.status.regraded && { at: seconds(data.status.regraded), text: 'graded anew' };
const SORTS = {
  strength: ['Strongest first', (a, b) => (known(b.rating) ? sure(b) : -Infinity) - (known(a.rating) ? sure(a) : -Infinity)],
  cost: ['Cheapest decisions first', (a, b) => (a.cost_us ?? Infinity) - (b.cost_us ?? Infinity)],
  load: ['Lightest on the server first', (a, b) => (a.server_load ?? Infinity) - (b.server_load ?? Infinity)],
  newest: ['Newest first', (a, b) => b.created.localeCompare(a.created)],
};
const GONE = new Set(['dropped', 'failed', 'duplicate']);

const inFinal = (ai, data) => data.finals.some((final) => final.all_starts.some((row) => row.id === ai.id));
/** Out of the ranking: an AI of a final stays, also when the league keeps another one that plays alike. */
export const gone = (ai, data) => ai.state === 'replaced' || (GONE.has(ai.state) && !inFinal(ai, data));

/** The rated AIs in the order of their places. */
export const ranked = (data) => data.ais.filter((ai) => known(ai.rating) && !gone(ai, data)).sort(SORTS.strength[1]);

let sort = 'strength';
let everyone = false;
/** On a phone the table shows its first rows until the reader asks for all (style.css). */
const FIRST_ROWS = 12;
let whole = false;

const STATE_NAMES = {
  building: 'waiting for its tests',
  failed: 'did not work',
  duplicate: 'copy of another AI',
  dropped: 'dropped',
  replaced: 'replaced by a new version',
  champion: 'champion',
};

/** The state in words, nothing for an AI that simply plays. Of two that play alike the tournament says which. */
export const stateName = (ai) =>
  (ai.state === 'duplicate' && ai.why?.replace(/ and is not clearly better$/, '')) || STATE_NAMES[ai.state];

const byline = (ai) => [ai.family, ai.by ? `by ${ai.by} with ${ai.agent}` : ai.agent ?? (isGameAi(ai) ? OLD_AI : null)].filter(Boolean).join(' · ');

function headline(data, rated) {
  const [first] = rated;
  if (!first) return empty('No AI has a rating yet. The ranking appears after the first ranked game.');
  const close = rated.filter((ai) => ai !== first && ai.rating + margin(ai) >= first.rating - margin(first));
  const alive = data.ais.filter((ai) => ai.state === 'active' || ai.state === 'champion').length;
  const second = rated.slice(1).sort((a, b) => b.rating - a.rating)[0];
  let certain = 'It is alone in the ranking.';
  if (close.length) certain = `Too early to be sure: ${plural(close.length, 'other AI')} could still be the strongest.`;
  else if (second) certain = `It is clearly ahead of ${second.name}, by ${number(first.rating - second.rating)} points.`;
  return h(
    'div',
    { class: 'headline' },
    h(
      'div',
      { class: 'leader-card' },
      h('span', { class: 'label' }, 'Strongest now, by the live rating'),
      h('strong', {}, aiLink(first)),
      h('p', {}, `${number(first.rating)} ± ${number(margin(first))}. ${certain}`),
      first.idea && h('p', { class: 'quiet clamp' }, first.idea),
    ),
    h(
      'dl',
      { class: 'tiles' },
      [
        ['Ranked games', number(data.ranked_games)],
        ['AIs written', number(data.ais.filter((ai) => ai.kind !== 'reference').length)],
        ['Still playing', number(alive)],
        ['Families', number(data.families.length)],
      ].map(([label, value]) => h('div', {}, h('dt', {}, label), h('dd', {}, value))),
    ),
  );
}

function overTime(data, rated) {
  const top = new Set(rated.slice(0, NAMED).map((ai) => ai.id));
  const lines = data.ais
    .filter((ai) => ai.curve.length > 1)
    .map((ai) => ({
      name: ai.name,
      family: ai.family,
      colour: colour(ai.family),
      points: ai.curve,
      quiet: !top.has(ai.id),
      label: top.has(ai.id) ? ai.name : null,
    }));
  if (!lines.length) return null;
  const families = [...new Set(rated.slice(0, NAMED).map((ai) => ai.family))];
  return section(
    'Ratings over time',
    `The ${plural(Math.min(NAMED, rated.length), 'strongest AI')} in the colour of ${rated.length === 1 ? 'its' : 'their'} family, all others in grey.${data.status.regraded ? ' Ratings from before “graded anew” do not compare with those after it.' : ''}`,
    legend(families),
    timeChart('Rating of every AI over time', lines, { mark: regraded(data) }),
  );
}

function ranking(data, rated) {
  const reference = data.ais.find((ai) => isGameAi(ai) && known(ai.rating));
  const shown = data.ais.filter((ai) => everyone || !gone(ai, data));
  const hidden = data.ais.filter((ai) => gone(ai, data)).length;
  const places = new Map(rated.map((ai, i) => [ai.id, i + 1]));
  const range = strip(
    shown.filter((ai) => known(ai.rating)),
    reference,
  );
  const rows = [...shown].sort(SORTS[sort][1]);
  const columns = [
    { title: '#', as: 'place', cell: (ai) => places.get(ai.id) ?? '–' },
    {
      title: 'AI',
      as: 'who',
      cell: (ai) => [
        aiLink(ai),
        h('small', {}, byline(ai), stateName(ai) && h('em', {}, ` ${stateName(ai)}`)),
      ],
    },
    {
      title: 'Rating',
      n: true,
      as: 'rating',
      cell: (ai) => (known(ai.rating) ? [h('b', {}, number(ai.rating)), h('small', {}, ` ± ${number(margin(ai))}`)] : 'none yet'),
    },
    { title: 'Likely range', as: 'range', cell: (ai) => (known(ai.rating) ? range(ai, colour(ai.family)) : null) },
    { title: 'Games', n: true, as: 'fact', cell: (ai) => number(ai.games) },
    data.ais.some((ai) => ai.wins > 0) && { title: 'Won', n: true, as: 'fact', cell: (ai) => share(ai.wins, ai.games) },
    anyone(data.ais, 'cost_us') && { title: 'Per decision', n: true, as: 'fact', note: 'Processor time of one decision', cell: (ai) => micros(ai.cost_us) },
    anyone(data.ais, 'server_load') && { title: 'Server load', n: true, as: 'fact', note: `Work its play causes on the server; 1 is ${OLD_AI}`, cell: load },
  ].filter(Boolean);
  const controls = h(
    'div',
    { class: 'controls' },
    h(
      'label',
      {},
      'Order ',
      h(
        'select',
        {
          onchange: (event) => {
            sort = event.target.value;
            data.redraw();
          },
        },
        Object.entries(SORTS)
          .filter(([key]) => key !== 'load' || anyone(data.ais, 'server_load'))
          .map(([key, [title]]) => h('option', { value: key, selected: key === sort }, title)),
      ),
    ),
    hidden > 0 &&
      h(
        'label',
        {},
        h('input', {
          type: 'checkbox',
          checked: everyone,
          onchange: (event) => {
            everyone = event.target.checked;
            data.redraw();
          },
        }),
        ` Show the ${number(hidden)} that no longer play`,
      ),
  );
  return section(
    'Every AI, by the live rating',
    `The first is the one whose rating is high for sure: the order follows the lower end of the bar. The bar is where the true rating lies nineteen times in twenty; more games make it shorter.${reference ? ` The upright line is ${OLD_AI}.` : ''}`,
    controls,
    table(columns, rows, whole || rows.length <= FIRST_ROWS ? 'ranking' : 'ranking first'),
    !whole &&
      rows.length > FIRST_ROWS &&
      h(
        'button',
        {
          class: 'all',
          onclick: () => {
            whole = true;
            data.redraw();
          },
        },
        `Show all ${number(rows.length)}`,
      ),
  );
}

const either = new Intl.ListFormat('en-GB', { type: 'disjunction' });

/** How large and how long the ranked games are, from the kinds the league plays now. */
function sizes({ settings }) {
  const large = settings.filter((one) => known(one.minutes));
  if (!large.length) return '';
  const all = (key) => either.format([...new Set(large.map((one) => one[key]))].sort((a, b) => a - b).map(number));
  return ` They have ${all('realms')} realms and stop after ${all('minutes')} minutes, unless one realm conquers all others before.`;
}

function rules(data) {
  const { limits } = data.status;
  return section(
    'What the ranking counts',
    [
      `The large games count, where every realm plays against all others.${sizes(data.status)}`,
      FITNESS,
      `The AIs swap starting places. The yardstick, ${OLD_AI}, stays at 1500.`,
      'Practice games of the coding agents count too, with less weight, when the league picked the map and the opponents. The duel of a new AI shows that it works, and counts only a little.',
      data.status.regraded &&
        `Every game was graded again by this rule on ${when(seconds(data.status.regraded))}, so ratings from before do not compare with those after; finals decided before keep their result.`,
    ]
      .filter(Boolean)
      .join(' '),
    limits.length > 0 && [h('p', { class: 'note' }, 'What it does not show yet:'), h('ul', { class: 'limits' }, limits.map((text) => h('li', {}, text)))],
  );
}

/** The limits hold for an AI that decides twice a second. */
const LEVELS = { light: 'Light, up to 0.6 ms', middle: 'Middle, up to 1.2 ms', heavy: 'Heavy, up to 25 ms' };

function levels(best) {
  return h(
    'ul',
    { class: 'levels' },
    best.map(({ level, ai }) =>
      h(
        'li',
        {},
        h('b', {}, LEVELS[level]),
        aiLink(ai),
        h(
          'span',
          { class: 'note' },
          `Rating ${number(ai.rating)} ± ${number(margin(ai))}`,
          known(ai.cost_us) && `, ${micros(ai.cost_us)} a decision`,
          known(ai.thread_of_199) && `. 199 realms of it think with ${Number(ai.thread_of_199.toPrecision(2))} of one processor thread`,
          '.',
        ),
      ),
    ),
  );
}

function cost(data) {
  const best = data.best_of_level.map(([level, id]) => ({ level, ai: data.byId.get(id) })).filter(({ ai }) => ai);
  const leads = (ai) => best.some((one) => one.ai === ai);
  const dots = data.ais
    .filter((ai) => known(ai.rating) && ai.cost_us > 0 && (leads(ai) || (ai.games >= data.settled_games && !gone(ai, data))))
    .map((ai) => ({ x: ai.cost_us, y: ai.rating, error: best.length ? margin(ai) : 0, best: leads(ai), name: ai.name, href: `#/ai/${encodeURIComponent(ai.id)}` }));
  if (dots.length < 3) return null;
  if (best.length)
    return section(
      'Strength against thinking time',
      'Each AI that still plays: processor time per decision, cheaper to the left, against its rating with the range it likely lies in. An AI competes within its level, which is what one that decides twice a second may use for each decision; one that decides less often may use more. The best of each level is blue.',
      costChart('Rating against decision cost', dots, micros),
      levels(best),
    );
  for (const dot of dots) dot.best = !dots.some((d) => d !== dot && d.x <= dot.x && d.y >= dot.y && (d.x < dot.x || d.y > dot.y));
  return section(
    'Strong or cheap',
    'Rating against processor time per decision, cheaper to the left. The blue AIs are the ones to choose from: nothing is both stronger and cheaper than they are.',
    costChart('Rating against decision cost', dots, micros),
  );
}

export function rankingView(data) {
  if (!data.ais.length)
    return { title: 'AI tournament', nodes: [empty('No AI has been written yet. The first ones appear here as soon as the first round starts.'), rules(data)] };
  const rated = ranked(data);
  const newest = data.videos.slice(0, 2);
  const [last, ...earlier] = data.finals.map((final, i) => finalView(final, data, i === 0 ? rated.slice(0, 3) : []));
  return {
    title: 'AI tournament',
    nodes: [
      newest.length ? section('Newest videos', null, videoCards(newest, data)) : null,
      headline(data, rated),
      runningFinal(data),
      last,
      overTime(data, rated),
      ranking(data, rated),
      cost(data),
      ...earlier,
      rules(data),
    ].filter(Boolean),
  };
}
