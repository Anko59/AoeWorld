// First view: the world, its greatest realms, the wars and the fights of now.
import { arms } from '../arms.js';
import { lineChart } from '../charts/lines.js';
import { clock, h, nothing, panel, percent, plot, short, sum, whole } from '../dom.js';
import { happened, words } from '../story.js';
import { pickedCard } from './card.js';
import { LENSES, provinceAt, worldMap } from './map.js';

const figure = (value, label, note) => h('div', { class: 'figure' }, h('b', {}, value), h('span', {}, label), note && h('small', {}, note));

function figures(match, at) {
  const total = name => sum(match.realms.map(realm => match.of(name, realm, at)));
  const alive = match.realms.length - match.falls.filter(fall => fall.at <= at).length;
  const men = total('pop'), recent = match.back(10, at);
  const villagers = total('vil');
  return h('div', { class: 'figures' },
    figure(`${alive}`, alive === 1 ? 'realm stands' : 'realms stand', `${match.realms.length - alive} have fallen`),
    figure(short(men), 'people', `${Math.round(percent(villagers, men))}% are villagers`),
    figure(short(total('losses')), 'dead so far', `${whole((total('losses') - sum(match.realms.map(realm => match.of('losses', realm, at - recent)))) / (recent * match.minutes))} a minute now`),
    figure(short(total('value')), 'army worth', 'food, wood, gold and stone'),
    figure(short(total('stock')), 'in the stores', `${Math.round(percent(match.of('stock', match.you, at), total('stock')))}% of it is ${match.you.you ? 'yours' : `in ${match.you.name}`}`));
}

export function greatest(match, at, count, choose) {
  const top = match.best('tiles', at, count);
  const most = match.of('tiles', top[0], at);
  return h('table', { class: 'ledger' },
    h('thead', {}, h('tr', {}, ['', 'Realm', 'Land', 'People', 'Army', 'Killed', 'Lost'].map((name, i) => h('th', { class: i > 2 && 'number' }, name)))),
    h('tbody', {}, top.map((realm, i) => h('tr', { class: realm.you && 'you', onclick: () => choose(realm) },
      h('td', { class: 'place' }, i + 1),
      h('td', {}, h('span', { class: 'who' }, arms(realm, 18), realm.name)),
      h('td', { class: 'bar' }, h('i', { style: `width:${0.58 * percent(match.of('tiles', realm, at), most)}%;background:${realm.colour}` }), h('span', {}, short(match.of('tiles', realm, at)))),
      ['pop', 'value', 'kills', 'losses'].map(name => h('td', { class: 'number' }, short(match.of(name, realm, at))))))));
}

/** Two sides pull on one bar: the longer side has killed more. */
export function tugs(match, at, count) {
  const wars = match.warsAt(at);
  if (!wars.length) return nothing(match.peace(at));
  const most = wars[0].killsA + wars[0].killsB;
  return h('div', { class: 'tugs' }, wars.slice(0, count).map(({ a, b, killsA, killsB }) => {
    const [left, right, won, lost] = killsA >= killsB ? [a, b, killsA, killsB] : [b, a, killsB, killsA];
    return h('div', { class: 'tug' },
      h('span', { class: 'who right', title: left.name }, h('span', {}, left.name), arms(left, 18)),
      h('span', { class: 'rope', style: `--long:${(100 * (won + lost)) / most}%` },
        h('i', { style: `flex:${won};background:${left.colour}` }, short(won)), h('i', { style: `flex:${Math.max(lost, 1)};background:${right.colour}` }, short(lost))),
      h('span', { class: 'who', title: right.name }, arms(right, 18), h('span', {}, right.name)));
  }));
}

export function fightsNow(match, count, { go, ground }) {
  if (!match.fights.length) return nothing('Nobody is fighting now.');
  return h('ol', { class: 'fights' }, match.fights.slice(0, count).map(([x, y, fighters, players]) => {
    const [[leader], ...others] = Object.entries(players).sort((a, b) => b[1] - a[1]);
    const place = provinceAt(match, ground, x, y);
    return h('li', {}, arms(match.realms[leader], 20),
      h('span', {}, h('b', {}, match.realms[leader].name), others.length ? ` and ${match.realms[others[0][0]].name}` : '', h('small', {}, place ? `in ${place}` : 'at sea')),
      h('span', { class: 'force', style: `width:${(100 * fighters) / match.fights[0][2]}%` }, Object.entries(players).sort((a, b) => b[1] - a[1]).map(([id, men]) => h('i', { style: `flex:${men};background:${match.realms[id].colour}`, title: `${match.realms[id].name}: ${whole(men)}` }))),
      h('strong', {}, whole(fighters)), h('button', { type: 'button', onclick: () => go(x, y) }, 'Go'));
  }));
}

const NOTES = {
  land: (match, at) => (match.land ? `Who holds each province at ${at}.` : 'Each province in the colour of the realm with most towns in it.'),
  armies: () => 'Every army with a General; the larger, the more men.',
  fights: () => 'Where men fight now; the brighter, the more fighters.',
  size: (_, at) => `Land held at ${at}: the larger the disc, the more land.`,
  story: (match, at, step) => (step + 0.5 < match.since ? `Pacts are only recorded ${match.sinceWhen}.` : `Who held a pact at ${at}: truces in green, allies in blue.`),
};

/** The latest pacts and wars before the moment that is looked at. */
function chronicle(match, at, count) {
  const told = happened(match).filter(event => event.at <= at + 0.5).slice(-count).reverse();
  if (!told.length) return nothing(`No new pact and no new war is recorded until ${clock(at * match.minutes)}.`);
  return h('ol', { class: 'chronicle' }, told.map(event => h('li', {}, h('time', {}, clock(event.at * match.minutes)), arms(match.realms[event.id], 18), arms(match.realms[event.with], 18), h('span', {}, words(match, event)))));
}

export function worldView(match, state, tools) {
  const map = worldMap(match, state, tools), at = clock(state.at * match.minutes);
  const story = happened(match).length > 0;
  const lenses = h('div', { class: 'seg' }, LENSES.filter(([key]) => key !== 'story' || match.events?.some(event => ['truce', 'alliance'].includes(event.kind))).map(([key, label]) => h('button', { type: 'button', 'aria-pressed': String(state.lens === key), onclick: () => tools.set({ lens: key }) }, label)));
  const leaders = match.best('tiles', state.at, 8);
  const table = panel('The greatest realms', `by the land they hold${match.since === undefined ? '' : `; killed ${match.sinceWhen}`}`, greatest(match, state.at, 10, realm => tools.set({ picked: { id: realm.id, kind: 'land', x: realm.tcs[0]?.[0], y: realm.tcs[0]?.[1] } })));
  const land = panel('Land through time', 'tiles held', plot((width, height) => lineChart(leaders.map(realm => ({ realm, values: match.series.tiles[realm.id] })), { width, height, minutes: match.minutes, at: state.at })));
  const fights = panel('Largest fights now', 'men fighting', fightsNow(match, 7, tools));
  const last = story && state.lens !== 'fights' ? panel('What happened', 'pacts made and wars begun', chronicle(match, state.at, 9)) : fights;
  return h('div', { class: 'view world' },
    h('section', { class: 'panel atlas' }, map.box, lenses, h('p', { class: 'map-note' }, NOTES[state.lens](match, at, state.at), h('small', {}, 'Scroll to come closer; closest opens the live map. Click for a card.'))),
    figures(match, state.at),
    state.picked ? [pickedCard(match, { ...state.picked, place: state.picked.x === undefined ? undefined : provinceAt(match, tools.ground, state.picked.x, state.picked.y) }, state.at, { close: () => tools.set({ picked: null }), go: state.picked.x === undefined ? null : tools.go, compare: tools.compare }), land, last]
      : [table, land, panel('The deadliest wars', `killed by each side ${match.sinceWhen}`, tugs(match, state.at, 9)), last]);
}
