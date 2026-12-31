// The workshop: which coding agent works on what, what is being tested, what
// no longer plays and why, and the dollars spent against each limit.
import { FITNESS, OLD_AI, ago, anyone, dollars, empty, h, known, number, plural, s, section, table } from './dom.js';
import { stageName } from './games.js';
import { gone, stateName } from './ranking.js';
import { aiLink } from './shields.js';

const NEWEST = 15;
const JOBS = {
  scratch: 'Writes an AI from nothing',
  improve: 'Improves an AI',
  combine: 'Combines two AIs',
};
const PURPOSES = { league: 'counts in the ranking', trial: 'a test of a new AI', practice: 'practice of a coding agent' };

const author = (model, effort) => [model, effort && `${effort} effort`].filter(Boolean).join(', ');
const links = (ids, data) => ids.map((id) => aiLink(data.byId.get(id), id));

function parents(ids, data) {
  return ids.length ? h('span', { class: 'cast' }, links(ids, data)) : 'from nothing';
}

const either = new Intl.ListFormat('en-GB', { type: 'disjunction' });

/** How large and how long the ranked games are, from the kinds the league plays now. */
function sizes({ settings }) {
  const large = settings.filter((one) => known(one.minutes));
  if (!large.length) return '';
  const all = (key) => either.format([...new Set(large.map((one) => one[key]))].sort((a, b) => a - b).map(number));
  return ` They have ${all('realms')} realms and stop after ${all('minutes')} minutes, unless one realm conquers all others before.`;
}

// A worked example at the time limit. A quarter of the strength gives half a point.
function rules(data) {
  const steps = [
    ['Write', 'Start fresh or rewrite a parent', 'M5 22l1-5L20 3l4 4L10 21zM16 7l4 4M14 23h10'],
    ['Test', 'Build, check for copies, play a duel', 'M4 13l7 7L24 5M5 5h6M23 15v8H5v-4'],
    ['Rank', 'Swap starts and compare rivals', 'M3 23V12h7v11M10 23V5h8v18M18 23V16h7v7M2 23h24'],
    ['Retire', 'Set aside copies and weaker AIs', 'M3 5h22v5H3zM5 10v13h18V10M11 15h6'],
  ];
  const score = (label, value, caption) => h('li', {},
    h('div', {}, h('b', {}, label), h('strong', {}, String(value))),
    h('span', { class: 'meter' }, h('i', { style: `width:${value * 100}%` })),
    h('small', {}, caption));
  return section('How an AI enters and leaves the league', null,
    h('ol', { class: 'process' }, steps.map(([name, text, d]) => h('li', {},
      s('svg', { viewBox: '0 0 28 28', 'aria-hidden': 'true' }, s('path', { d })),
      h('b', {}, name), h('small', {}, text)))),
    h('h3', {}, 'How a game scores · examples'),
    h('ul', { class: 'scores' },
      score('Conquest', 1, 'Last realm standing'),
      score('At the time limit', 0.5, 'Held ¼ of all strength throughout'),
      score('Fell halfway', 0.125, 'Held ¼ until it fell')),
    h('details', {}, h('summary', {}, 'Scoring and game sizes'),
      h('p', {}, FITNESS),
      h('p', {}, `Large games carry more weight.${sizes(data.status)} Practice games of the coding agents count when the league chose the opponents and map. Duels count little.`),
      h('p', {}, `The yardstick, ${OLD_AI}, stays at 1,500. The ranking score is the lower end of the rating range. Ratings before a reset do not compare with those after it.`)),
    data.status.limits.length > 0 && h('details', {}, h('summary', {}, 'Limits of this round'),
      h('ul', { class: 'limits' }, data.status.limits.map((text) => h('li', {}, text)))));
}

function working(data) {
  const { mutators } = data.status;
  const columns = [
    {
      title: 'Coding agent',
      as: 'who',
      cell: (one) => [h('b', {}, one.name || one.model), h('small', {}, author(one.model, one.effort))],
    },
    {
      title: 'Job',
      as: 'wide',
      cell: (one) => [
        `${JOBS[one.job] ?? 'Works on an AI'}: ${one.brief}`,
        one.from.length > 0 && h('div', { class: 'cast' }, h('small', {}, 'starts from'), links(one.from, data)),
      ],
    },
    { title: 'Now', as: 'fact', cell: (one) => one.doing || '–' },
    {
      title: 'Minutes',
      n: true,
      as: 'fact',
      cell: (one) => `${number(one.minutes)}${known(one.of_minutes) ? ` of ${number(one.of_minutes)}` : ''}`,
    },
    anyone(mutators, 'practice_games') && { title: 'Practice games', n: true, as: 'fact', cell: (one) => number(one.practice_games) },
  ].filter(Boolean);
  return section(
    'At work now',
    null,
    mutators.length ? table(columns, mutators) : empty('No coding agent is at work at the moment.'),
  );
}

function playing(data) {
  const { running } = data.status;
  if (!running.length) return null;
  const columns = [
    {
      title: 'Game',
      as: 'who',
      cell: (game) => [
        h('b', {}, game.map || 'Unnamed map'),
        h('small', {}, [stageName(game.stage), PURPOSES[game.purpose]].filter(Boolean).join(' · ')),
      ],
    },
    { title: 'AIs', as: 'wide', cell: (game) => h('span', { class: 'cast' }, links(game.ais, data)) },
    { title: 'Running for', n: true, as: 'fact', cell: (game) => (known(game.minutes) ? `${number(game.minutes)} min` : '–') },
  ];
  return section('Games being played', null, table(columns, running));
}

/** From this many games on the league measures the computing time of a kind; before, it guesses. */
const MEASURED = 4;

function computing(one) {
  if (!known(one.core_seconds)) return '–';
  const minutes = Math.max(1, Math.round(one.core_seconds / 60));
  const time = minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
  return one.games >= MEASURED ? time : `${time}, a guess`;
}

function kinds(data) {
  // A small game that only coding agents play for practice has no length; it shows once one was played.
  const rows = data.status.settings.filter((one) => known(one.minutes) || one.games > 0);
  if (!rows.length) return null;
  const size = (one) => (one.from_save || one.nightly ? 0 : 1e6 * one.realms + (one.minutes ?? 0));
  const largest = rows.reduce((a, b) => (size(b) > size(a) ? b : a));
  const foretells = (one) => {
    if (one.nightly) return 'counts by itself';
    if (one === largest) return 'the others are judged by it';
    return one.learned ? 'learned from games' : 'still a guess';
  };
  const columns = [
    {
      title: 'Kind',
      as: 'who',
      cell: (one) => [
        h('b', {}, plural(one.realms, 'realm')),
        h('small', {}, [!known(one.minutes) && (one.realms === 2 ? 'the test of a new AI' : 'practice of a coding agent'), one.from_save && 'from a saved game', one.wide && 'four times the ground for each', one.nightly && 'each night on GitHub'].filter(Boolean).join(' · ')),
      ],
    },
    { title: 'Stops after', n: true, as: 'fact', cell: (one) => (known(one.minutes) ? `${number(one.minutes)} min` : '–') },
    { title: 'Games so far', n: true, as: 'fact', cell: (one) => number(one.games) },
    { title: 'Computing time of one', n: true, as: 'fact', cell: computing },
    { title: 'What it says about the longest games of 50', as: 'fact', cell: foretells },
  ];
  return section(
    'Kinds of games',
    'The largest and longest games come closest to what the AIs are meant for, but take the most computing time. The smaller ones are played as far as they foretell who does well in the longest games of 50 realms. The nightly game of 99 counts too, but is not weighed against the others.',
    table(columns, rows, 'agents'),
  );
}

function waiting(data) {
  const { waiting: tests, postponed } = data.status;
  const list = (title, note, rows) => rows.length > 0 && section(title, note, h('ul', { class: 'plain' }, rows));
  return [
    list(
      'Waiting for their tests',
      'A new AI has to build and play one test game before it enters the ranked games.',
      tests.map((one) => h('li', { class: 'cast' }, aiLink(data.byId.get(one.id), one.id), h('span', {}, one.why))),
    ),
    list(
      'Jobs without an AI so far',
      null,
      postponed.map((one) => h('li', {}, h('b', {}, one.name || one.id), `, ${[one.brief, one.why].filter(Boolean).join(': ')}`)),
    ),
  ];
}

function money(data) {
  const { costs } = data.status;
  if (!costs.length) return null;
  const limited = (one) => known(one.cap_usd);
  const columns = [
    { title: 'Coding agent', as: 'who', cell: (one) => [h('b', {}, one.name), !one.on && h('small', {}, 'not taking part')] },
    {
      title: 'Of its limit',
      as: 'range',
      cell: (one) =>
        limited(one) && one.cap_usd > 0
          ? h(
              'span',
              { class: 'meter', role: 'img', 'aria-label': `${dollars(one.usd ?? 0)} of ${dollars(one.cap_usd)}` },
              h('i', { style: `width:${Math.min(100, (100 * (one.usd ?? 0)) / one.cap_usd)}%;background:var(--series-1)` }),
            )
          : null,
    },
    {
      title: 'Spent',
      n: true,
      as: 'fact',
      cell: (one) => (limited(one) ? `${dollars(one.usd ?? 0)} of ${dollars(one.cap_usd)}` : 'on a subscription'),
    },
  ];
  return section('Money', 'An agent that is paid by use stops when it reaches its limit.', table(columns, costs));
}

const written = (data) => data.ais.filter((ai) => ai.agent).sort((a, b) => b.created.localeCompare(a.created));

function newest(data) {
  const all = written(data);
  if (!all.length) return null;
  const columns = [
    {
      title: 'AI',
      as: 'who',
      cell: (ai) => [
        aiLink(ai),
        h('small', {}, `${author(ai.agent, ai.effort)} · ${ago(ai.created)}`),
        ai.idea && h('p', { class: 'why clamp' }, ai.idea),
      ],
    },
    { title: 'Made from', as: 'wide', cell: (ai) => parents(ai.parents, data) },
    { title: 'Now', as: 'fact', cell: (ai) => stateName(ai) ?? 'plays' },
  ];
  return section('Newest AIs', `${plural(all.length, 'AI')} written so far.`, table(columns, all.slice(0, NEWEST), 'games'));
}

function lost(data) {
  const all = written(data).filter((ai) => gone(ai, data));
  if (!all.length) return null;
  const columns = [
    { title: 'AI', as: 'who', cell: (ai) => [aiLink(ai), h('small', {}, author(ai.agent, ai.effort))] },
    { title: 'What happened', as: 'wide', cell: (ai) => (ai.state === 'duplicate' && ai.why ? ai.why : [h('b', {}, stateName(ai)), ai.why && `: ${ai.why}`]) },
  ];
  return section('No longer playing', null, table(columns, all, 'games'));
}

export function workshopView(data) {
  return {
    title: 'Workshop',
    nodes: [rules(data), working(data), playing(data), kinds(data), waiting(data), money(data), newest(data), lost(data)].flat().filter(Boolean),
  };
}
