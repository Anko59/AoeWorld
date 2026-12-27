// Parts of a whole through the match, one lying on the other.
import { ceiling, nothing, s, short } from '../dom.js';
import { apart, gridLines, timeAxis } from './lines.js';

/** `layers`: [{ name, colour, values }], the first at the bottom. */
export function areaChart(layers, { width, height, minutes, at, format = short, middle = false, label = 120, max: fixed, empty = 'Nothing recorded yet.' }) {
  const left = middle ? 8 : 52, top = 10, bottom = height - 22, right = width - label;
  const last = layers[0].values.length - 1;
  const totals = layers[0].values.map((_, i) => layers.reduce((sum, layer) => sum + (layer.values[i] ?? 0), 0));
  if (!totals.some(total => total)) return nothing(empty);
  const max = middle ? Math.max(...totals) : fixed ?? ceiling(Math.max(...totals));
  const x = i => left + ((right - left) * i) / last;
  const y = value => bottom - ((bottom - top) * Math.min(value, max)) / max;
  let floor = middle ? totals.map(total => (max - total) / 2) : totals.map(() => 0);
  const drawn = layers.map(layer => {
    const from = floor;
    floor = from.map((value, i) => value + (layer.values[i] ?? 0));
    const up = floor.map((value, i) => `${x(i).toFixed(1)} ${y(value).toFixed(1)}`);
    const down = from.map((value, i) => `${x(i).toFixed(1)} ${y(value).toFixed(1)}`).reverse();
    return { ...layer, d: `M${up.join('L')}L${down.join('L')}Z`, mid: y((floor[last] + from[last]) / 2) };
  });
  const ends = apart(drawn.map(layer => layer.mid), 16, top + 6, bottom - 2);
  return s('svg', { width, height, class: 'chart' },
    !middle && gridLines({ y, max, left, right, format }),
    drawn.map(layer => s('path', { d: layer.d, fill: layer.colour, class: 'area' }, s('title', {}, layer.name))),
    timeAxis({ x, last, minutes, top, bottom, at }),
    drawn.map((layer, i) => [
      s('rect', { x: right + 8, y: ends[i] - 5, width: 10, height: 10, fill: layer.colour }),
      s('text', { x: right + 23, y: ends[i] + 4, class: 'name' }, layer.name),
    ]));
}
