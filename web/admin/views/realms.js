// Realms: all of them at one glance through time, and up to four side by side.
import { arms } from '../arms.js';
import { lineChart } from '../charts/lines.js';
import { clock, h, panel, plot, s, short } from '../dom.js';
import { GOODS } from './economy.js';

const MEASURES = [['tiles', 'Land'], ['pop', 'People'], ['value', 'Army'], ['kills', 'Killed'], ['vil', 'Villagers']];
const SEAL = [['tiles', 'Land'], ['pop', 'People'], ['value', 'Army'], ['kills', 'Killed'], ['vil', 'Villagers'], ['stock', 'Stores']];

/** One thread for each realm, the longest life and largest land first; dark is much, bare is gone. */
function threads(match, state, choose) {
  const last = match.last;
  const values = realm => match.series[state.measure][realm.id];
  const fell = realm => match.falls.find(fall => fall.realm === realm)?.at ?? last + 1;
  const order = [...match.realms].sort((a, b) => fell(b) - fell(a) || values(b)[last] - values(a)[last]);
  const most = Array.from({ length: last + 1 }, (_, i) => Math.max(1, ...match.realms.map(realm => values(realm)[i])));
  return plot((width, height) => {
    const left = 4, top = 4, foot = 20, thread = (height - top - foot) / order.length;
    const canvas = h('canvas', { width: width * 2, height: height * 2, style: `width:${width}px;height:${height}px` });
    const ink = canvas.getContext('2d');
    ink.scale(2, 2);
    const step = (width - left * 2) / (last + 1);
    order.forEach((realm, row) => values(realm).forEach((value, i) => {
      if (!value || i >= fell(realm)) return;
      ink.globalAlpha = 0.12 + 0.88 * Math.sqrt(value / most[i]);
      ink.fillStyle = realm.colour;
      ink.fillRect(left + i * step, top + row * thread, step + 0.3, thread - 0.5);
    }));
    ink.globalAlpha = 1;
    ink.font = "14px 'Linux Libertine', serif";
    ink.fillStyle = '#5b4429';
    for (let t = 30; t <= last * match.minutes; t += 30) ink.fillText(clock(t), left + (t / match.minutes) * step - 10, height - 5);
    ink.fillStyle = '#d9a520';
    ink.fillRect(left + state.at * step, top, 1.5, height - top - foot);
    canvas.addEventListener('click', event => choose(order[Math.min(order.length - 1, Math.max(0, Math.floor((event.offsetY - top) / thread)))]));
    canvas.addEventListener('pointermove', event => {
      const realm = order[Math.floor((event.offsetY - top) / thread)];
      const i = Math.min(last, Math.max(0, Math.floor((event.offsetX - left) / step)));
      canvas.title = realm ? `${realm.name} at ${clock(i * match.minutes)}: ${short(values(realm)[i])}` : '';
    });
    return canvas;
  }, 'threads');
}

/** Six measures against the best realm of the world in each. */
function seal(match, realm, at) {
  const size = 232, middle = size / 2, radius = 64;
  const spot = (i, part) => [middle + Math.sin((i * Math.PI) / 3) * radius * part, middle - Math.cos((i * Math.PI) / 3) * radius * part];
  const ring = part => SEAL.map((_, i) => spot(i, part).map(value => value.toFixed(1)).join(' ')).join('L');
  const parts = SEAL.map(([key]) => Math.sqrt(match.of(key, realm, at) / Math.max(1, match.of(key, match.best(key, at, 1)[0], at))));
  return s('svg', { width: size, height: size, class: 'chart seal' }, [1, 0.66, 0.33].map(part => s('path', { d: `M${ring(part)}Z`, class: 'ring' })),
    s('path', { d: `M${parts.map((part, i) => spot(i, Math.max(part, 0.03)).map(value => value.toFixed(1)).join(' ')).join('L')}Z`, fill: realm.colour, stroke: realm.colour, class: 'shape' }),
    SEAL.map(([key, name], i) => {
      const [x, y] = spot(i, i % 3 ? 1.5 : 1.3);
      return [s('text', { x, y: y - 2, 'text-anchor': 'middle', class: 'axis' }, name), s('text', { x, y: y + 12, 'text-anchor': 'middle', class: 'worth' }, short(match.of(key, realm, at)))];
    }));
}

function card(match, realm, at, remove) {
  const units = Object.entries(realm.units).filter(([name]) => name !== 'Villager').sort((a, b) => b[1] - a[1]).slice(0, 5);
  const spaced = name => name.replace(/([a-z])([A-Z])/g, '$1 $2');
  return h('article', { class: realm.you ? 'card you' : 'card' }, h('header', {}, arms(realm, 30), h('div', {}, h('strong', { class: 'realm' }, realm.name), h('p', {}, `${realm.civ ? `${realm.civ}, ` : ''}${realm.alive ? `${realm.age} Age` : 'fallen'}, ${realm.tcs.length} towns${realm.castles ? `, ${realm.castles} castles` : ''}`, realm.plays && h('br'), realm.plays && `played by ${realm.plays}`)), h('button', { type: 'button', 'aria-label': `Take ${realm.name} away`, onclick: () => remove(realm) }, '×')),
    seal(match, realm, at),
    h('ul', { class: 'units' }, units.map(([name, count]) => h('li', {}, h('span', {}, spaced(name)), h('b', {}, short(count))))),
    h('div', { class: 'goods' }, GOODS.map(([key, name, colour]) => h('span', { title: name }, h('i', { style: `background:${colour}` }), short(realm.stock[key])))));
}

export function realmsView(match, state, tools) {
  const pinned = state.pinned.map(id => match.realms[id]);
  const toggle = realm => tools.set({ pinned: state.pinned.includes(realm.id) ? state.pinned.filter(id => id !== realm.id) : [...state.pinned, realm.id].slice(-4) });
  const names = h('datalist', { id: 'realm-names' }, match.realms.map(realm => h('option', { value: realm.name })));
  const search = h('input', { type: 'search', list: 'realm-names', placeholder: 'Find a realm', 'aria-label': 'Find a realm', onchange: event => {
    const found = match.realms.find(realm => realm.name.toLowerCase() === event.target.value.trim().toLowerCase());
    if (found && !state.pinned.includes(found.id)) toggle(found);
  } });
  const chart = ([key, name]) => panel(name, null, plot((width, height) => lineChart(pinned.map(realm => ({ realm, values: match.series[key][realm.id] })), { width, height, minutes: match.minutes, at: state.at })));
  return h('div', { class: 'view realms' },
    panel(`All ${match.realms.length} realms`, 'a thread each: strong colour is much, bare is fallen',
      h('div', { class: 'seg' }, MEASURES.map(([key, name]) => h('button', { type: 'button', 'aria-pressed': String(state.measure === key), onclick: () => tools.set({ measure: key }) }, name))), threads(match, state, toggle)),
    h('div', { class: 'compare' }, h('div', { class: 'finder' }, search, names, h('span', {}, 'Up to four side by side. The outer ring is the best realm of the world.')),
      h('div', { class: 'cards' }, pinned.map(realm => card(match, realm, state.at, toggle))),
      h('div', { class: 'charts' }, MEASURES.slice(0, 4).map(chart))));
}
