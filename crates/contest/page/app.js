// The Captains' tournament, drawn from captains.json (docs/scale/captains.md, "The page").
// Names and ideas are written by coding agents: they only ever become text.
import { compact, h, number, plural, signed } from '../ai/dom.js';

const LOCAL = ['localhost', '127.0.0.1'].includes(location.hostname);
const SOURCE = LOCAL
  ? 'captains.json'
  : 'https://raw.githubusercontent.com/Anko59/AoeWorld/ai-results/captains.json';
const VERSION = 1;
const BUILT_IN = { Today: 'Today’s Captain', Idle: 'Does nothing' };
const named = (name) => (Object.hasOwn(BUILT_IN, name) ? BUILT_IN[name] : name.replaceAll('_', ' '));
const view = document.getElementById('view');

const section = (title, ...rest) => h('section', {}, h('h2', {}, title), rest);
const tile = (label, value) => h('div', {}, h('dt', {}, label), h('dd', {}, value));

/** A bar of `share` of the whole, with a mark where today's Captain stands. */
const bar = (share, mark) =>
  h(
    'span',
    { class: 'gauge', 'aria-hidden': 'true' },
    h('i', { style: `width:${100 * share}%` }),
    h('u', { style: `left:${100 * mark}%` }),
  );

function first(data) {
  const leader = data.minds.find((mind) => mind.name === data.leader);
  const guests = data.minds.filter((mind) => !Object.hasOwn(BUILT_IN, mind.name));
  const text = guests.length === 0 ? 'No new mind has played yet.' : leader?.idea;
  const fights = [...data.runs, ...data.seasons].reduce((sum, run) => sum + run.fights, 0);
  return h(
    'section',
    { class: 'first' },
    h('div', { class: 'lead' }, h('span', { class: 'quiet' }, 'Leads now'), h('strong', {}, named(data.leader)), h('p', {}, text)),
    h(
      'dl',
      { class: 'numbers' },
      tile('New minds', number(guests.length)),
      tile('Kinds of scene', number(data.kinds.length)),
      tile('Fights', number(fights)),
      tile('Nights', number(new Set(data.runs.map((run) => run.night)).size + data.seasons.reduce((sum, season) => sum + season.nights, 0))),
    ),
  );
}

function verdict(sum) {
  if (sum.verdict === 'better') return h('small', { class: 'good' }, 'Better than today');
  if (sum.verdict === 'worse') return h('small', { class: 'bad' }, 'Worse than today');
  return undefined;
}

/** How much land was played, said once for all kinds. */
function land(mind, needed) {
  const least = Math.min(...Object.values(mind.kinds).map((sum) => sum.land));
  const open = Object.values(mind.kinds).filter((sum) => sum.verdict === 'open').length;
  if (open === 0) return undefined;
  const decided = open === Object.keys(mind.kinds).length ? 'Nothing is decided yet' : `${plural(open, 'kind')} undecided`;
  return h('p', { class: 'note' }, `${decided}: ${plural(least, 'piece')} of land played, at least ${needed} needed.`);
}

function scene(kind, sum) {
  if (!sum) return h('li', {}, h('div', { class: 'words' }, h('span', {}, kind.title), h('small', {}, 'Not played yet')));
  return h(
    'li',
    { title: `${kind.title}: ${number(sum.points)} points, today’s Captain ${number(sum.today)}` },
    h(
      'div',
      { class: 'words' },
      h('span', {}, kind.title),
      h('b', {}, number(sum.points), ' ', h('small', {}, `today ${number(sum.today)}`)),
    ),
    bar(sum.points / 100, sum.today / 100),
    verdict(sum),
  );
}

function scenes(data, mind, choose) {
  const rivals = data.minds.filter((other) => other.name !== 'Today');
  const groups = [...new Set(data.kinds.map((kind) => kind.group))];
  return section(
    'Scene by scene',
    h(
      'div',
      { class: 'choose', role: 'group', 'aria-label': 'Mind' },
      rivals.map((other) =>
        h('button', { type: 'button', 'aria-pressed': String(other === mind), onclick: () => choose(other.name) }, named(other.name)),
      ),
    ),
    h('p', { class: 'idea' }, mind.idea),
    land(mind, data.land_needed),
    h('ul', { class: 'key' }, h('li', {}, h('i'), `${named(mind.name)}, points of 100`), h('li', {}, h('i'), 'Today’s Captain')),
    h(
      'div',
      { class: 'groups-of-scenes' },
      groups.map((group) =>
        h(
          'div',
          {},
          h('h3', {}, group),
          h(
            'ul',
            { class: 'scores-list' },
            data.kinds
              .filter((kind) => kind.group === group)
              .map((kind) => scene(kind, mind.kinds[kind.kind])),
          ),
        ),
      ),
    ),
  );
}

function everyone(data) {
  const title = (kind) => data.kinds.find((other) => other.kind === kind)?.title ?? '–';
  const row = (mind) => {
    const today = mind.name === 'Today';
    return h(
      'tr',
      {},
      h('td', {}, h('b', {}, named(mind.name))),
      h('td', { class: 'n' }, today ? '–' : mind.better),
      h('td', { class: 'n' }, today ? '–' : mind.worse),
      h('td', {}, today ? '–' : `${title(mind.weakest)} (${signed(mind.margin)})`),
      h('td', { class: 'n' }, mind.nights),
    );
  };
  return section(
    'All minds',
    h('p', { class: 'note' }, 'To lead, a mind must be better in at least one kind of scene and worse in none.'),
    h(
      'div',
      { class: 'scroll' },
      h(
        'table',
        {},
        h('thead', {}, h('tr', {}, h('th', {}, 'Mind'), h('th', { class: 'n' }, 'Better in'), h('th', { class: 'n' }, 'Worse in'), h('th', {}, 'Weakest scene'), h('th', { class: 'n' }, 'Nights'))),
        h('tbody', {}, data.minds.map(row)),
      ),
    ),
  );
}

function cost(data) {
  const counted = data.minds.filter((mind) => mind.cost);
  if (counted.length === 0) return section('Computing cost', h('p', { class: 'quiet' }, 'Not counted yet.'));
  const most = Math.max(...counted.flatMap((mind) => [mind.cost.captains, mind.cost.today_captains]));
  return section(
    'Computing cost',
    h('p', { class: 'note' }, 'Processor instructions of the Captains for each soldier, ten times a second. Not part of the points.'),
    h(
      'ul',
      { class: 'scores-list cost' },
      counted.map((mind) =>
        h(
          'li',
          {},
          h('div', { class: 'words' }, h('span', {}, named(mind.name)), h('b', {}, compact(mind.cost.captains), ' ', h('small', {}, `whole game ${compact(mind.cost.game)}`))),
          bar(mind.cost.captains / most, mind.cost.today_captains / most),
        ),
      ),
    ),
  );
}

function history(data) {
  const runs = data.runs.toReversed().map((run) => {
    const guests = run.minds.map((mind) => mind.name).filter((name) => !Object.hasOwn(BUILT_IN, name));
    return h(
      'tr',
      {},
      h('td', {}, run.date),
      h('td', {}, guests.length > 0 ? guests.map(named).join(', ') : 'Today’s Captain only'),
      h('td', { class: 'n' }, number(run.fights)),
      h('td', {}, h('b', {}, named(run.leader))),
    );
  });
  const seasons = data.seasons.toReversed().map((season) =>
    h(
      'tr',
      {},
      h('td', {}, `until ${season.until}`),
      h('td', {}, `${plural(season.nights, 'night')} under earlier rules`),
      h('td', { class: 'n' }, number(season.fights)),
      h('td', {}, h('b', {}, named(season.leader))),
    ),
  );
  return section(
    'History',
    h(
      'div',
      { class: 'scroll' },
      h(
        'table',
        {},
        h('thead', {}, h('tr', {}, h('th', {}, 'Day'), h('th', {}, 'Played'), h('th', { class: 'n' }, 'Fights'), h('th', {}, 'Led afterwards'))),
        h('tbody', {}, runs, seasons),
      ),
    ),
    h('p', { class: 'built' }, `Game version ${data.engine.slice(0, 9)}, ${data.updated}`),
  );
}

function draw(data, name) {
  const rivals = data.minds.filter((mind) => mind.name !== 'Today');
  const mind = rivals.find((other) => other.name === name) ?? rivals[0];
  const choose = (next) => {
    remember(next);
    draw(data, next);
  };
  view.replaceChildren(...[first(data), mind && scenes(data, mind, choose), everyone(data), cost(data), history(data)].filter(Boolean));
}

const remember = (name) => globalThis.history.replaceState(null, '', `#${name}`);

try {
  const answer = await fetch(SOURCE, { cache: 'no-cache' });
  if (answer.status === 404) {
    view.replaceChildren(h('p', { class: 'empty' }, 'The tournament has not started yet.'));
  } else {
    if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
    const data = await answer.json();
    if (data.version !== VERSION) throw new Error(`version ${data.version}`);
    draw(data, location.hash.slice(1));
  }
} catch (error) {
  view.replaceChildren(h('p', { class: 'empty' }, `The results could not be read (${error.message}).`));
}
