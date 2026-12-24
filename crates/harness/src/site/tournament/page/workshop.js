// The workshop: which coding agent works on what, what is being tested, what
// no longer plays and why, and the dollars spent against each limit.
import { ago, anyone, dollars, empty, h, known, number, plural, section, table } from './dom.js';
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

function waiting(data) {
  const { waiting: tests, postponed } = data.status;
  const list = (title, note, rows) => rows.length > 0 && section(title, note, h('ul', { class: 'plain' }, rows));
  return [
    list(
      'Waiting for their tests',
      'A new AI has to build and play a few short duels before it enters the ranked games.',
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
    nodes: [working(data), playing(data), waiting(data), money(data), newest(data), lost(data)].flat().filter(Boolean),
  };
}
