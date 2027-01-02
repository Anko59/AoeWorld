// The ranking: who leads and how sure that is, ratings over time, every AI,
// and strength against decision cost.
import { costChart } from './charts.js';
import { OLD_AI, anyone, empty, h, isGameAi, known, load, margin, micros, number, plural, section, share, sure, table } from './dom.js';
import { historyChart } from './history.js';
import { videoCards } from './games.js';
import { aiLink } from './shields.js';

const NAMED = 5;
const SORTS = {
  strength: ['Highest score first', (a, b) => (known(b.rating) ? sure(b) : -Infinity) - (known(a.rating) ? sure(a) : -Infinity)],
  cost: ['Cheapest decisions first', (a, b) => (a.cost_us ?? Infinity) - (b.cost_us ?? Infinity)],
  load: ['Lightest on the server first', (a, b) => (a.server_load ?? Infinity) - (b.server_load ?? Infinity)],
  newest: ['Newest first', (a, b) => b.created.localeCompare(a.created)],
};
const GONE = new Set(['dropped', 'failed', 'duplicate']);

const inFinal = (ai, data) => data.finals.some((final) => final.all_starts.some((row) => row.id === ai.id));
/** Out of the ranking: an AI of a final stays, also when the league keeps another one that plays alike. */
export const gone = (ai, data) => ai.state === 'paused' || ai.state === 'replaced' || (GONE.has(ai.state) && !inFinal(ai, data));

/** The rated AIs in the order of their places. */
export const ranked = (data) => data.ais.filter((ai) => known(ai.rating) && !gone(ai, data)).sort(SORTS.strength[1]);

let sort = 'strength';
let everyone = false;
const FIRST_ROWS = 8;
let whole = false;

const STATE_NAMES = {
  paused: 'paused on this engine',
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
  const second = rated[1];
  let certain = 'It is alone in the ranking.';
  if (close.length) certain = `${plural(close.length, 'other AI')} could still be the strongest.`;
  else if (second) certain = `It is clearly ahead of ${second.name}, by ${number(sure(first) - sure(second))} points.`;
  return h(
    'div',
    { class: 'headline' },
    h(
      'div',
      { class: 'leader-card' },
      h('span', { class: 'label' }, 'Live leader'),
      h('strong', {}, aiLink(first)),
      h('p', {}, h('b', {}, `Score ${number(sure(first))}`), ' · ', certain),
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
  const leaders = new Set(rated);
  const rows = [...rated, ...data.ais.filter((ai) => !leaders.has(ai))];
  const charts = historyChart(data, 'Rating of every AI over time', rows, NAMED, { perPeriod: 3 });
  const changes = data.status.patches ?? [];
  const notes = changes.length && h('details', {}, h('summary', {}, 'Engine changes · UTC'),
    h('ul', { class: 'limits' }, changes.map((text) => h('li', {}, text))));
  return (charts || notes) && section('Ratings over time', null, notes || null, charts);
}

function ranking(data, rated) {
  const shown = data.ais.filter((ai) => everyone || !gone(ai, data));
  const hidden = data.ais.filter((ai) => gone(ai, data)).length;
  const places = new Map(rated.map((ai, i) => [ai.id, i + 1]));
  const rows = [...shown].sort(SORTS[sort][1]);
  const columns = [
    { title: '#', as: 'place', cell: (ai) => places.get(ai.id) ?? '–' },
    {
      title: 'AI',
      as: 'who',
      cell: (ai) => [
        aiLink(ai),
        h('small', {}, `Written on ${ai.written_on || 'unknown'}`),
        h('small', {}, byline(ai), stateName(ai) && h('em', {}, ` ${stateName(ai)}`)),
      ],
    },
    {
      title: 'Score',
      n: true,
      as: 'rating',
      note: 'The lower end of the rating range',
      cell: (ai) => known(ai.rating) ? h('b', { title: `Rating ${number(ai.rating)} ± ${number(margin(ai))}` }, number(sure(ai))) : 'none yet',
    },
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
    'Live ranking',
    'Score = rating minus uncertainty',
    controls,
    table(columns, whole ? rows : rows.slice(0, FIRST_ROWS), 'ranking'),
    rows.length > FIRST_ROWS && h('button', {
      class: 'all', 'aria-expanded': String(whole),
      onclick: () => {
        whole = !whole;
        data.redraw();
        if (!whole) document.querySelector('.ranking').scrollIntoView();
      },
    }, whole ? 'Show fewer' : `Show all ${number(rows.length)}`),
  );
}

/** The limits hold for an AI that decides twice a second. */
const LEVELS = { quick: 'Quick, up to 0.3 ms', light: 'Light, up to 0.6 ms', middle: 'Middle, up to 1.2 ms', heavy: 'Heavy, up to 25 ms' };
/** What a realm takes of the server in a tick of its first hour. */
const LOADS = { light: 'Light, up to 0.25 ms a tick', middle: 'Middle, up to 0.5 ms a tick', heavy: 'Heavy, over 0.5 ms a tick' };

const thinks = (ai) => [
  known(ai.cost_us) && `, ${micros(ai.cost_us)} a decision`,
  known(ai.thread_of_199) && `. 199 realms of it think with ${Number(ai.thread_of_199.toPrecision(2))} of one processor thread`,
];

function leaders(best, names, more) {
  return h(
    'ul',
    { class: 'levels' },
    best.map(({ level, ai }) =>
      h(
        'li',
        {},
        h('b', {}, names[level]),
        aiLink(ai),
        h('span', { class: 'note' }, `Rating ${number(ai.rating)} ± ${number(margin(ai))}`, ...more(ai), '.'),
      ),
    ),
  );
}

/** The named leaders among `data.ais`, and a dot for every living AI at `across(ai)`. */
function against(data, leading, across) {
  const best = leading.map(([level, id]) => ({ level, ai: data.byId.get(id) })).filter(({ ai }) => ai);
  const leads = (ai) => best.some((one) => one.ai === ai);
  const dots = data.ais
    .filter((ai) => known(ai.rating) && across(ai) > 0 && (leads(ai) || (ai.games >= data.settled_games && !gone(ai, data))))
    .map((ai) => ({ x: across(ai), y: ai.rating, error: best.length ? margin(ai) : 0, best: leads(ai), name: ai.name, href: `#/ai/${encodeURIComponent(ai.id)}` }));
  return { best, dots };
}

function server(data) {
  const { best, dots } = against(data, data.best_of_load, (ai) => ai.server_load);
  if (dots.length < 3 || !best.length) return null;
  const fold = (value) => `${Number(value.toPrecision(2))}×`;
  return section(
    'Strength against server load',
    `How much work its play causes on the game server; 1× is ${OLD_AI} · Lighter to the left · Level leaders in blue`,
    costChart('Rating against server load', dots, fold),
    leaders(best, LOADS, (ai) => [known(ai.server_load) && `, ${fold(ai.server_load)} the work of ${OLD_AI}`]),
  );
}

function cost(data) {
  const { best, dots } = against(data, data.best_of_level, (ai) => ai.cost_us);
  if (dots.length < 3) return null;
  if (best.length)
    return section(
      'Strength against thinking time',
      'Cheaper to the left · Stronger at the top · Level leaders in blue',
      costChart('Rating against decision cost', dots, micros),
      leaders(best, LEVELS, thinks),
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
    return { title: 'AI tournament', nodes: [empty('No AI has been written yet. The first ones appear here as soon as the first round starts.')] };
  const rated = ranked(data);
  const newest = data.videos.slice(0, 2);
  const progress = data.status?.limits?.find((line) => line.startsWith('Ranked games · '));
  return {
    title: 'AI tournament',
    nodes: [
      progress && h('p', {}, progress),
      newest.length ? section('Newest videos', null, videoCards(newest, data)) : null,
      headline(data, rated),
      overTime(data, rated),
      ranking(data, rated),
      cost(data),
      server(data),
    ].filter(Boolean),
  };
}
