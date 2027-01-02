// The Captains' tournament, or with ?generals the Generals', each from its own file (docs/scale/captains.md, "The page").
// Names and ideas are written by coding agents: they only ever become text.
import { compact, h, number, plural, signed } from '../ai/dom.js';

const GENERALS = new URLSearchParams(location.search).has('generals');
const ONE = GENERALS ? 'General' : 'Captain';
const SOURCE = `captains/${ONE.toLowerCase()}s.json`;
const VERSION = 1;
const MOMENTS = { start: 'Start', way: 'On the way', decision: 'The decision' };
const BUILT_IN = { Today: `Today’s ${ONE}`, Idle: 'Does nothing' };
const named = (name) => (Object.hasOwn(BUILT_IN, name) ? BUILT_IN[name] : name.replaceAll('_', ' '));
const view = document.getElementById('view');

const section = (title, ...rest) => h('section', {}, h('h2', {}, title), rest);
const tile = (label, value) => h('div', {}, h('dt', {}, label), h('dd', {}, value));

/** A bar of `share` of the whole, with a mark where today's mind stands. */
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
  const text = guests.length === 0 ? `No new ${ONE} has played yet.` : leader?.idea;
  const fights = [...data.runs, ...data.seasons].reduce((sum, run) => sum + run.fights, 0);
  return h(
    'section',
    { class: 'first' },
    h('div', { class: 'lead' }, h('span', { class: 'quiet' }, 'Leads now'), h('strong', {}, named(data.leader)), h('p', {}, text)),
    h(
      'dl',
      { class: 'numbers' },
      tile(`New ${ONE}s`, number(guests.length)),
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

/** The scenes that have pictures, each with the name of the scene they show. None is no fault. */
let pictured = {};

function pictures(kind) {
  if (!Object.hasOwn(pictured, kind.kind)) return undefined;
  const picture = ([name, caption]) => {
    // A scene that changes gets new pictures under the same names.
    const src = `captains/pictures/${kind.kind}-${name}.jpg?${encodeURIComponent(pictured[kind.kind])}`;
    const alt = `${kind.title}: ${caption.toLowerCase()}`;
    return h('figure', {}, h('a', { href: src }, h('img', { loading: 'lazy', width: 960, height: 540, alt, src })), h('figcaption', {}, caption));
  };
  return h('div', { class: 'moments' }, Object.entries(MOMENTS).map(picture));
}

function scene(kind, sum) {
  if (!sum) return h('li', {}, h('div', { class: 'words' }, h('span', {}, kind.title), h('small', {}, 'Not played yet')), pictures(kind));
  return h(
    'li',
    { title: `${kind.title}: ${number(sum.points)} points, today’s ${ONE} ${number(sum.today)}` },
    h(
      'div',
      { class: 'words' },
      h('span', {}, kind.title),
      h('b', {}, number(sum.points), ' ', h('small', {}, `today ${number(sum.today)}`)),
    ),
    pictures(kind),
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
      { class: 'choose', role: 'group', 'aria-label': ONE },
      rivals.map((other) =>
        h('button', { type: 'button', 'aria-pressed': String(other === mind), onclick: () => choose(other.name) }, named(other.name)),
      ),
    ),
    h('p', { class: 'idea' }, mind.idea),
    land(mind, data.land_needed),
    h('ul', { class: 'key' }, h('li', {}, h('i'), `${named(mind.name)}, points of 100`), h('li', {}, h('i'), BUILT_IN.Today)),
    h(
      'div',
      { class: data.kinds.some((kind) => Object.hasOwn(pictured, kind.kind)) ? 'groups-of-scenes wide' : 'groups-of-scenes' },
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
    `All ${ONE}s`,
    h('p', { class: 'note' }, `To lead, a ${ONE} must be better in at least one kind of scene and worse in none.`),
    h(
      'div',
      { class: 'scroll' },
      h(
        'table',
        {},
        h('thead', {}, h('tr', {}, h('th', {}, ONE), h('th', { class: 'n' }, 'Better in'), h('th', { class: 'n' }, 'Worse in'), h('th', {}, 'Weakest scene'), h('th', { class: 'n' }, 'Nights'))),
        h('tbody', {}, data.minds.map(row)),
      ),
    ),
  );
}

function cost(data) {
  const counted = data.minds.filter((mind) => mind.cost);
  if (counted.length === 0) return section('Computing cost', h('p', { class: 'quiet' }, 'Not counted yet.'));
  const most = Math.max(...counted.flatMap((mind) => [mind.cost.game, mind.cost.today_game]));
  return section(
    'Computing cost',
    h('p', { class: 'note' }, `Processor instructions for each soldier, ten times a second, in fights led by each ${ONE}. The mark is today’s. Not part of the points.`),
    h(
      'ul',
      { class: 'scores-list cost' },
      counted.map((mind) =>
        h(
          'li',
          {},
          h('div', { class: 'words' }, h('span', {}, named(mind.name)), h('b', {}, compact(mind.cost.game), ' ', h('small', {}, `thinking ${mind.cost.captains.toFixed(1)}`))),
          bar(mind.cost.game / most, mind.cost.today_game / most),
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
      h('td', {}, guests.length > 0 ? guests.map(named).join(', ') : `${BUILT_IN.Today} only`),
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

document.title = `${ONE}s’ tournament · AoeWorld`;
document.querySelector('h1').textContent = `${ONE}s’ tournament`;
if (GENERALS) document.querySelector('.lede').textContent = 'Who leads several armies best?';
const other = (name, query, on) => h('a', { href: `captains.html${query}`, 'aria-current': on ? 'page' : 'false' }, name);
view.before(h('nav', { class: 'choose', 'aria-label': 'Tournament' }, other('Captains', '', !GENERALS), other('Generals', '?generals', GENERALS)));

try {
  const answer = await fetch(SOURCE, { cache: 'no-cache' });
  if (answer.status === 404) {
    view.replaceChildren(h('p', { class: 'empty' }, 'The tournament has not started yet.'));
  } else {
    if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
    const data = await answer.json();
    if (data.version !== VERSION) throw new Error(`version ${data.version}`);
    const made = await fetch('captains/pictures.json', { cache: 'no-cache' }).catch(() => undefined);
    if (made?.ok) pictured = await made.json().catch(() => ({}));
    draw(data, location.hash.slice(1));
  }
} catch (error) {
  view.replaceChildren(h('p', { class: 'empty' }, `The results could not be read (${error.message}).`));
}
