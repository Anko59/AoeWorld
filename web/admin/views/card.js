// The card of one realm: how it stands against the best, its army, its stores,
// its wars and its pacts. Beside the map it also tells what was clicked.
import { arms } from '../arms.js';
import { clock, h, plural, s, short, whole } from '../dom.js';
import { pactsAt } from '../story.js';

export const GOODS = [['food', 'Food', '#b04a38'], ['wood', 'Wood', '#7d5a33'], ['gold', 'Gold', '#d3a01f'], ['stone', 'Stone', '#7f8890']];
const SEAL = [['tiles', 'Land'], ['pop', 'People'], ['value', 'Army'], ['kills', 'Killed'], ['vil', 'Villagers'], ['stock', 'Stores']];

/** Six measures against the best realm of the world in each. */
function seal(match, realm, at) {
  const size = 232, middle = size / 2, radius = 64;
  const spot = (i, part) => [middle + Math.sin((i * Math.PI) / 3) * radius * part, middle - Math.cos((i * Math.PI) / 3) * radius * part];
  const path = parts => `M${parts.map((part, i) => spot(i, part).map(value => value.toFixed(1)).join(' ')).join('L')}Z`;
  const parts = SEAL.map(([key]) => Math.max(0.03, Math.sqrt(match.of(key, realm, at) / Math.max(1, match.of(key, match.best(key, at, 1)[0], at)))));
  return s('svg', { width: size, height: size, class: 'chart seal' }, [1, 0.66, 0.33].map(part => s('path', { d: path(SEAL.map(() => part)), class: 'ring' })),
    s('path', { d: path(parts), fill: realm.colour, stroke: realm.ink, class: 'shape' }),
    SEAL.map(([key, name], i) => {
      const [x, y] = spot(i, i % 3 ? 1.5 : 1.3);
      return [s('text', { x, y: y - 2, 'text-anchor': 'middle', class: 'axis' }, name), s('text', { x, y: y + 12, 'text-anchor': 'middle', class: 'worth' }, short(match.of(key, realm, at)))];
    }));
}

const spaced = name => name.replace(/([a-z])([A-Z])/g, '$1 $2');
const standing = realm => [realm.civ, realm.alive ? `${realm.age} Age` : 'fallen', plural(realm.tcs.length, 'town'), realm.castles && plural(realm.castles, 'castle')].filter(Boolean).join(', ');
/** People and computer players side by side: who, or which AI, plays this realm. */
const player = realm => (realm.plays ? `played by ${realm.plays}` : realm.you ? 'played by you' : 'a computer player');

export function realmCard(match, realm, at, { close, units = 5 }) {
  const army = Object.entries(realm.units).filter(([name]) => name !== 'Villager').sort((a, b) => b[1] - a[1]).slice(0, units);
  return h('article', { class: realm.you ? 'card you' : 'card' },
    h('header', {}, arms(realm, 30), h('div', {}, h('strong', { class: 'realm' }, realm.name), h('p', {}, standing(realm), h('br'), player(realm))),
      h('button', { type: 'button', 'aria-label': `Take ${realm.name} away`, onclick: () => close(realm) }, '×')),
    seal(match, realm, at),
    h('ul', { class: 'units' }, army.map(([name, count]) => h('li', {}, h('span', {}, realm.names[name] ?? spaced(name)), h('b', {}, short(count))))),
    h('div', { class: 'goods' }, GOODS.map(([key, name, colour]) => h('span', { title: name }, h('i', { style: `background:${colour}` }), short(realm.stock[key])))));
}

const THINGS = { army: ({ size }) => `Army of ${plural(size, 'man', 'men')}`, town: () => 'A town', fight: ({ size }) => `A fight of ${plural(size, 'man', 'men')}`, land: () => 'Its land', unit: ({ name }) => spaced(name ?? 'Unit') };

/** The card with its wars and pacts; `picked`: { id, kind, x, y, size, name, place }. */
export function pickedCard(match, picked, at, { close, go, compare }) {
  const realm = match.realms[picked.id];
  const wars = match.warsAt(at).filter(({ a, b }) => a === realm || b === realm).slice(0, 4);
  const pacts = pactsAt(match, at).filter(event => event.id === realm.id || event.with === realm.id).slice(0, 4);
  const other = event => match.realms[event.id === realm.id ? event.with : event.id];
  return h('section', { class: 'panel picked', 'aria-label': realm.name },
    h('div', { class: 'thing' }, h('b', {}, THINGS[picked.kind](picked)), picked.place && ` in ${picked.place}`,
      go && h('button', { type: 'button', onclick: () => go(picked.x, picked.y) }, 'Go there'), compare && h('button', { type: 'button', onclick: () => compare(realm) }, 'Compare')),
    realmCard(match, realm, at, { close, units: 6 }),
    h('div', { class: 'enemies' }, h('h2', {}, match.since === undefined ? 'Its wars' : `Its wars ${match.sinceWhen}`), wars.length ? h('ul', {}, wars.map(({ a, b, killsA, killsB }) => {
      const enemy = a === realm ? b : a, [won, lost] = a === realm ? [killsA, killsB] : [killsB, killsA];
      return h('li', {}, h('span', { class: 'who' }, arms(enemy, 16), enemy.name), h('span', {}, `killed ${whole(won)}, lost ${whole(lost)}`));
    })) : h('p', {}, match.since === undefined ? 'It has fought nobody yet.' : 'It has fought nobody.'),
    pacts.length > 0 && [h('h2', {}, 'Its pacts'), h('ul', {}, pacts.map(event => h('li', {}, h('span', { class: 'who' }, arms(other(event), 16), other(event).name),
      h('span', {}, event.kind === 'truce' ? `truce${event.until ? ` until ${clock(event.until * match.minutes)}` : ''}` : 'ally'))))]));
}
