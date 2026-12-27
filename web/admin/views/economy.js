// Economy: what the world brings in, who works well, and where it piles up.
import { arms } from '../arms.js';
import { areaChart } from '../charts/areas.js';
import { gridLines, lineChart, steps } from '../charts/lines.js';
import { squares } from '../charts/treemap.js';
import { names } from '../charts/names.js';
import { ceiling, h, nothing, panel, plot, s, short, sum, whole } from '../dom.js';
import { agesChart, workChart } from './ages.js';
import { GOODS } from './card.js';

/** Each minute's gain, the mean of three steps and of a minute and a half at least. */
function perMinute(match, values) {
  const wide = Math.max(3, match.back(1.5, match.last));
  return values.map((_, i) => sum(values.slice(Math.max(0, i + 1 - wide), i + 1)) / (Math.min(i + 1, wide) * match.minutes));
}
/** What a realm brought in each minute of the last ten. */
function income(match, realm, at) {
  const steps = match.back(10, at);
  return sum(GOODS.map(([key]) => sum(match.series[key][realm.id].slice(at + 1 - steps, at + 1)))) / (steps * match.minutes);
}

/** Villagers against what they bring: a realm above the line has the better workers. */
function workers(match, at, width, height) {
  const left = 52, bottom = height - 34, top = 10, right = width - 14;
  const few = Math.min(10, match.of('vil', match.best('vil', at, 1)[0], at) / 20);
  const shown = match.realms.filter(realm => match.of('vil', realm, at) > few).map(realm => ({ realm, men: match.of('vil', realm, at), gain: income(match, realm, at) }));
  if (!sum(shown.map(one => one.gain))) return nothing('Nothing has been brought in yet.');
  const maxX = ceiling(Math.max(...shown.map(one => one.men))), maxY = ceiling(Math.max(...shown.map(one => one.gain)));
  const mean = sum(shown.map(one => one.gain)) / sum(shown.map(one => one.men));
  const x = value => left + ((right - left) * value) / maxX, y = value => bottom - ((bottom - top) * value) / maxY;
  const reach = Math.min(maxX, maxY / mean);
  const named = new Set([...[...shown].sort((a, b) => b.gain - a.gain).slice(0, 9), ...[...shown].sort((a, b) => b.men - a.men).slice(0, 4)]);
  return s('svg', { width, height, class: 'chart' }, gridLines({ y, max: maxY, left, right }),
    Array.from({ length: steps(maxX) }, (_, i) => (maxX * (i + 1)) / steps(maxX)).map(men => s('text', { x: x(men), y: bottom + 15, 'text-anchor': men === maxX ? 'end' : 'middle', class: 'tick' }, short(men))),
    s('line', { x1: x(0), y1: y(0), x2: x(reach), y2: y(reach * mean), class: 'mean' }), s('text', { x: x(reach) - 6, y: y(reach * mean) + 24, 'text-anchor': 'end', class: 'axis halo' }, `the world: ${mean.toFixed(1)} a minute each`),
    s('text', { x: right, y: bottom + 30, 'text-anchor': 'end', class: 'axis' }, 'villagers'), s('text', { x: left + 8, y: top + 14, class: 'axis' }, 'brought in each minute'),
    shown.map(({ realm, men, gain }) => s('circle', { cx: x(men), cy: y(gain), r: realm.you ? 8 : 5, fill: realm.colour, class: 'bubble' }, s('title', {}, `${realm.name}: ${whole(men)} villagers bring ${whole(gain)} a minute`))),
    names([...named].map(({ realm, men, gain }) => ({ realm, x: x(men), y: y(gain), r: realm.you ? 8 : 5 })), { left, right, top: top + 18, bottom }));
}

function stores(match, at, width, height) {
  const items = match.realms.map(realm => ({ realm, value: match.of('stock', realm, at) }));
  return h('div', { class: 'stores', style: `width:${width}px;height:${height}px` }, squares(items, width, height).filter(({ w, h: high }) => w > 2 && high > 2).map(({ realm, value, x, y, w, h: high }) =>
    h('div', { class: realm.light ? 'store light' : 'store', style: `left:${x}px;top:${y}px;width:${w - 2}px;height:${high - 2}px;background-color:${realm.colour}`, title: `${realm.name}: ${whole(value)}` }, w > 74 && high > 34 && [arms(realm, 16), h('b', {}, realm.name), high > 50 && h('span', {}, short(value))])));
}

export function economyView(match, { at }) {
  const world = GOODS.map(([key, name, colour]) => ({ name, colour, values: perMinute(match, match.world(key)) }));
  const own = GOODS.map(([key, name, colour]) => ({ name, colour, values: perMinute(match, match.series[key][match.you.id]) }));
  const further = [match.work && panel('What villagers do', 'all realms together', plot((width, height) => workChart(match, at, width, height))),
    match.events?.length && panel('The ages', 'how many realms are in each', plot((width, height) => agesChart(match, at, width, height)))].filter(Boolean);
  const leaders = [...match.realms].sort((a, b) => income(match, b, at) - income(match, a, at)).slice(0, 7);
  const share = (key, realm) => match.series[key][realm.id];
  return h('div', { class: `view economy more-${further.length}` },
    panel('What the world brings in', 'delivered each minute by all realms', plot((width, height) => areaChart(world, { width, height, minutes: match.minutes, at, middle: true, label: 90, empty: 'Nobody has brought anything in yet.' }))),
    panel('What lies unused', 'each square is the store of one realm', plot((width, height) => stores(match, at, width, height))),
    panel('How well they work', 'last ten minutes', plot((width, height) => workers(match, at, width, height))),
    panel(match.you.you ? 'What your realm brings in' : `What ${match.you.name} brings in`, 'delivered each minute', plot((width, height) => areaChart(own, { width, height, minutes: match.minutes, at, label: 90, empty: `${match.you.you ? 'Your' : 'Its'} villagers have brought nothing in yet.` }))),
    further.length ? further : panel('Villagers through time', 'the busiest realms now', plot((width, height) => lineChart(leaders.map(realm => ({ realm, values: share('vil', realm) })), { width, height, minutes: match.minutes, at }))));
}
