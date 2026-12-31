// What one ranked game looks like, for a person: the game in the middle of all of them, in
// plain numbers, and how those numbers moved from one version of the game to the next.
import { empty, h, known, number, plural } from './dom.js';

/** A version needs this many games before its middle one says anything; until then the one before stays. */
const ENOUGH = 5;
/** How many versions a tile's columns go back. */
const BACK = 8;
/** The time the server has for one step of the game, in milliseconds. */
const STEP = 100;
const MIDDLE = 2;

const tidy = (n) => (n < 10 ? n.toLocaleString('en-GB', { maximumFractionDigits: 1 }) : number(n));
const dated = (iso) => new Date(iso).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' });
const value = (version, path, at = MIDDLE) => version.rows[path]?.q[at];

const REALM = [
  ['size.units_produced', 'units trained'],
  ['size.villagers', 'villagers at the end'],
  ['size.completed_town_centers', 'Town Centers at the end'],
  ['size.buildings_produced', 'buildings started'],
  ['size.technologies_researched', 'technologies'],
];
const WAR = [
  ['fights.kills', 'units killed'],
  ['counters.domains_captured', 'towns and castles taken'],
  ['realm_meetings', 'pairs of realms that met'],
];

/** One measure over the versions, the newest last and in colour. */
function columns(versions, path, each) {
  const measured = versions.filter((v) => v.rows[path]);
  if (measured.length < 2) return null;
  const top = Math.max(...measured.map((v) => value(v, path))) || 1;
  const words = measured.map((v) => `${dated(v.latest)}: ${tidy(value(v, path) / each)}`).join(', ');
  return h('div', { class: 'columns', role: 'img', 'aria-label': words },
    h('div', {}, measured.map((v) => h('span', { title: `${dated(v.latest)}: ${tidy(value(v, path) / each)}` },
      h('i', { style: `height:${Math.max(3, (100 * value(v, path)) / top)}%` })))),
    h('small', {}, h('span', {}, dated(measured[0].latest)), h('span', {}, dated(measured.at(-1).latest))));
}

function tile(versions, each, [path, label]) {
  const newest = versions.at(-1);
  if (!newest.rows[path]) return null;
  const [low, high] = [0, 4].map((at) => value(newest, path, at));
  return h('li', {},
    h('strong', {}, tidy(value(newest, path) / each)),
    h('span', {}, label),
    h('small', {}, low === high ? 'the same in every game' : `from ${tidy(low / each)} to ${tidy(high / each)}`),
    columns(versions, path, each));
}

/** One bar cut into named parts. Every part says its share. */
function parts(newest, title, words, rows) {
  const all = rows.map(([path, name, colour]) => ({ name, colour, amount: [path].flat().reduce((sum, p) => sum + (value(newest, p) ?? 0), 0) }));
  const total = all.reduce((sum, part) => sum + part.amount, 0);
  if (!total) return null;
  const share = (part) => `${Math.round((100 * part.amount) / total)}%`;
  return h('figure', {},
    h('h3', {}, title),
    h('div', { class: 'parts', 'aria-hidden': 'true' },
      all.map((part) => h('i', { style: `flex-grow:${part.amount / total};background:var(${part.colour})` }))),
    h('ul', { class: 'legend' }, all.map((part) =>
      h('li', {}, h('i', { class: 'swatch', style: `background:var(${part.colour})` }), h('b', {}, share(part)), part.name))),
    words && h('p', { class: 'quiet' }, words));
}

/** How full something is, with its limit at the right end. */
function full(title, amount, words) {
  if (!known(amount)) return null;
  return h('figure', {},
    h('h3', {}, title),
    h('span', { class: 'meter' }, h('i', { style: `width:${Math.min(100, 100 * amount)}%;background:var(--series-1)` })),
    h('p', { class: 'quiet' }, words));
}

let size;

export function trendsView({ trends, redraw }) {
  const title = 'Game trends';
  const all = trends?.versions ?? [];
  if (!all.length) return { title, nodes: [empty('No ranked game is measured yet.')] };
  const sizes = [...new Set(all.map((v) => v.size))].sort((a, b) => a - b);
  if (!sizes.includes(size)) size = all[0].size;
  const same = all.filter((v) => v.size === size);
  const steady = same.filter((v) => v.games >= ENOUGH);
  const versions = (steady.length ? steady : same.slice(0, 1)).slice(0, BACK).reverse();
  const newest = versions.at(-1);
  const minutes = value(newest, 'minutes');
  const idle = value(newest, 'size.idle_villagers_permille');
  const slow = value(newest, 'cost.tick_ms.p95');
  return { title, nodes: [
    h('section', { class: 'typical' },
      h('div', { class: 'controls' },
        h('h2', {}, `A typical game: ${plural(size, 'AI realm')}${known(minutes) ? `, ${number(minutes)} minutes` : ''}`),
        sizes.length > 1 && h('select', { 'aria-label': 'Size of the game', onchange(e) { size = Number(e.target.value); redraw(); } },
          sizes.map((n) => h('option', { value: n, selected: n === size }, plural(n, 'realm'))))),
      h('p', { class: 'lede' }, `The middle one of ${plural(newest.games, 'ranked game')} on ${plural(newest.maps, 'map')}, the last on ${dated(newest.latest)}. Under each number: the lowest and the highest game.`)),
    h('section', { class: 'typical' },
      h('h2', {}, 'What one realm does'),
      h('ul', { class: 'tiles' }, REALM.map((m) => tile(versions, size, m)))),
    h('section', { class: 'typical' },
      h('h2', {}, 'The wars of all realms'),
      h('ul', { class: 'tiles' }, WAR.map((m) => tile(versions, 1, m)))),
    h('section', { class: 'typical figures' },
      parts(newest, 'What villagers bring home', null, [
        ['economy.delivered.food', 'food', '--series-8'], ['economy.delivered.wood', 'wood', '--series-6'],
        ['economy.delivered.gold', 'gold', '--series-4'], ['economy.delivered.stone', 'stone', '--other'],
      ]),
      parts(newest, 'What becomes of a unit sent on a longer walk', null, [
        ['arrival.marches.arrived', 'arrives', '--series-6'], ['arrival.marches.into_fight', 'meets a fight', '--series-8'],
        ['arrival.marches.replaced', 'gets another order first', '--series-1'],
        [['arrival.marches.stopped', 'arrival.marches.parked', 'arrival.marches.lost'], 'stops short, dies or goes inside', '--other'],
      ]),
      full('Villagers at work', known(idle) ? 1 - idle / 1000 : null, known(idle) && `${tidy(idle / 10)}% stand idle. In the worst game: ${tidy(value(newest, 'size.idle_villagers_permille', 4) / 10)}%.`),
      full('How hard the server works', known(slow) ? slow / STEP : null, known(slow) && `The slow steps of the game take ${tidy(slow)} of the ${STEP} milliseconds they may take. In the heaviest game: ${tidy(value(newest, 'cost.tick_ms.p95', 4))}.`)),
  ] };
}
