// Realms: all of them at one glance through time, and up to four side by side.
import { arms } from '../arms.js';
import { apart, lineChart } from '../charts/lines.js';
import { clock, h, marks, nothing, panel, plot, short } from '../dom.js';
import { realmCard } from './card.js';

const MEASURES = [['tiles', 'Land'], ['pop', 'People'], ['value', 'Army'], ['kills', 'Killed'], ['vil', 'Villagers']];

/** Room for the names of the compared realms beside their threads. */
const GUTTER = 138;

/** One thread for each realm, the longest life and largest land first; dark is much, bare is gone. */
function threads(match, state, choose) {
  const last = match.last;
  const values = realm => match.series[state.measure][realm.id];
  const fell = realm => match.falls.find(fall => fall.realm === realm)?.at ?? last + 1;
  const order = [...match.realms].sort((a, b) => fell(b) - fell(a) || values(b)[last] - values(a)[last]);
  const most = Array.from({ length: last + 1 }, (_, i) => Math.max(1, ...match.realms.map(realm => values(realm)[i])));
  return plot((width, height) => {
    const left = GUTTER, top = 4, foot = 20, thread = (height - top - foot) / order.length;
    const canvas = h('canvas', { width: width * 2, height: height * 2, style: `width:${width}px;height:${height}px` });
    const ink = canvas.getContext('2d');
    ink.scale(2, 2);
    const step = (width - left - 4) / (last + 1);
    order.forEach((realm, row) => values(realm).forEach((value, i) => {
      if (!value || i >= fell(realm)) return;
      ink.globalAlpha = 0.12 + 0.88 * Math.sqrt(value / most[i]);
      ink.fillStyle = realm.colour;
      ink.fillRect(left + i * step, top + row * thread, step + 0.3, thread - 0.5);
    }));
    ink.globalAlpha = 1;
    ink.font = "14px 'Linux Libertine', serif";
    ink.fillStyle = '#5b4429';
    for (const t of marks(last * match.minutes).slice(1)) ink.fillText(clock(t), left + (t / match.minutes) * step - 10, height - 5);
    ink.fillStyle = '#d9a520';
    ink.fillRect(left + state.at * step, top, 1.5, height - top - foot);
    const rowOf = event => Math.min(order.length - 1, Math.max(0, Math.floor((event.offsetY - top) / thread)));
    const tip = h('div', { class: 'tip', hidden: true }), line = h('div', { class: 'thread-line', hidden: true });
    canvas.addEventListener('click', event => choose(order[rowOf(event)]));
    canvas.addEventListener('pointermove', event => {
      const realm = order[rowOf(event)], i = Math.min(last, Math.max(0, Math.floor((event.offsetX - left) / step)));
      tip.hidden = line.hidden = false;
      line.style.cssText = `top:${top + rowOf(event) * thread - 2}px;left:${left}px;height:${thread + 3}px;width:${width - left - 4}px`;
      tip.replaceChildren(h('b', {}, arms(realm, 18), ` ${realm.name}`), h('br'), i >= fell(realm) ? 'fallen' : `${clock(i * match.minutes)}: ${short(values(realm)[i])}`, h('br'), h('small', {}, state.pinned.includes(realm.id) ? 'click to take it away' : 'click to compare it'));
      tip.style.transform = `translate(${Math.min(Math.max(0, event.offsetX + 16), width - 190)}px, ${Math.min(event.offsetY + 14, height - 78)}px)`;
    });
    canvas.addEventListener('pointerleave', () => { tip.hidden = line.hidden = true; });
    // A few realms have room for every name and its number, many only for the compared ones.
    const told = thread >= 24 ? order : state.pinned.map(id => match.realms[id]), high = thread >= 42 ? 40 : 22;
    const wished = told.map(realm => top + (order.indexOf(realm) + 0.5) * thread);
    const places = apart(wished, high, top + high / 2, height - foot - high / 2);
    const labels = told.map((realm, i) => h('button', { type: 'button', class: state.pinned.includes(realm.id) ? 'thread-name pinned' : 'thread-name', style: `top:${places[i] - high / 2}px;height:${high}px;width:${GUTTER - 10}px`, onclick: () => choose(realm) },
      arms(realm, 15), h('span', {}, realm.name, high > 22 && h('small', {}, state.at >= fell(realm) ? 'fallen' : short(values(realm)[state.at])))));
    ink.strokeStyle = '#2a1c0e';
    ink.lineWidth = 1;
    told.forEach((_, i) => { if (Math.abs(places[i] - wished[i]) < 2) return; ink.beginPath(); ink.moveTo(left - 9, places[i]); ink.lineTo(left - 1, wished[i]); ink.stroke(); });
    return h('div', { style: `width:${width}px;height:${height}px` }, canvas, line, labels, tip);
  }, 'threads');
}

export function realmsView(match, state, tools) {
  const pinned = state.pinned.map(id => match.realms[id]);
  const toggle = realm => tools.set({ pinned: state.pinned.includes(realm.id) ? state.pinned.filter(id => id !== realm.id) : [...state.pinned, realm.id].slice(-4) });
  const names = h('datalist', { id: 'realm-names' }, match.realms.map(realm => h('option', { value: realm.name })));
  const search = h('input', { type: 'search', list: 'realm-names', placeholder: 'Find a realm', 'aria-label': 'Find a realm', onchange: event => {
    const found = match.realms.find(realm => realm.name.toLowerCase() === event.target.value.trim().toLowerCase());
    if (found && !state.pinned.includes(found.id)) toggle(found);
  } });
  const chart = ([key, name]) => panel(name, key === 'kills' && match.since !== undefined ? match.sinceWhen : null, plot((width, height) => lineChart(pinned.map(realm => ({ realm, values: match.series[key][realm.id] })), { width, height, minutes: match.minutes, at: state.at, empty: !pinned.length ? 'Choose a realm on the left.' : key === 'kills' ? 'None of them has killed anybody yet.' : undefined })));
  return h('div', { class: 'view realms' },
    panel(`All ${match.realms.length} realms`, 'point at a thread for its name, click to compare it',
      h('div', { class: 'seg' }, MEASURES.map(([key, name]) => h('button', { type: 'button', 'aria-pressed': String(state.measure === key), onclick: () => tools.set({ measure: key }) }, name))), threads(match, state, toggle)),
    h('div', { class: 'compare' }, h('div', { class: 'finder' }, search, names, h('span', {}, 'Up to four side by side. The outer ring is the best realm of the world.')),
      h('div', { class: 'cards' }, !pinned.length && nothing('Choose a realm on the left, or find it by its name.'), pinned.map(realm => realmCard(match, realm, state.at, { close: toggle }))),
      h('div', { class: 'charts' }, MEASURES.slice(0, 4).map(chart))));
}
