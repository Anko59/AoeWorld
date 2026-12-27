// Parts of a whole through the match, one lying on the other.
import { ceiling, clamp, nothing, s, short } from '../dom.js';
import { apart, gridLines, timeAxis, unrecorded } from './lines.js';

/** `layers`: [{ name, colour, values }], the first at the bottom. Nothing is known before step `from`; `counts` writes each layer's number beside its name. */
export function areaChart(layers, { width, height, minutes, at, format = short, middle = false, label = 120, max: fixed, from: first = 0, counts = false, empty = 'Nothing recorded yet.' }) {
  const left = middle ? 8 : 52, top = 10, bottom = height - 22, right = width - label;
  const last = layers[0].values.length - 1;
  // A record of one step still gets a strip of its own.
  const start = clamp(first, 0, last - 1), value = (layer, i) => layer.values[Math.max(i, first)] ?? 0;
  const steps = Array.from({ length: last + 1 - start }, (_, i) => start + i);
  const totals = steps.map(i => layers.reduce((sum, layer) => sum + value(layer, i), 0));
  if (!totals.some(total => total)) return nothing(empty);
  const max = middle ? Math.max(...totals) : fixed ?? ceiling(Math.max(...totals));
  const x = i => left + ((right - left) * i) / last;
  const y = amount => bottom - ((bottom - top) * Math.min(amount, max)) / max;
  let floor = middle ? totals.map(total => (max - total) / 2) : totals.map(() => 0);
  const drawn = layers.map(layer => {
    const from = floor;
    floor = from.map((under, i) => under + value(layer, steps[i]));
    const up = floor.map((edge, i) => `${x(steps[i]).toFixed(1)} ${y(edge).toFixed(1)}`);
    const down = from.map((edge, i) => `${x(steps[i]).toFixed(1)} ${y(edge).toFixed(1)}`).reverse();
    return { ...layer, d: `M${up.join('L')}L${down.join('L')}Z`, mid: y((floor.at(-1) + from.at(-1)) / 2) };
  });
  const ends = apart(drawn.map(layer => layer.mid), 16, top + 6, bottom - 2);
  return s('svg', { width, height, class: 'chart' },
    !middle && gridLines({ y, max, left, right, format }),
    unrecorded(left, x(start), top, bottom),
    drawn.map(layer => s('path', { d: layer.d, fill: layer.colour, class: 'area' }, s('title', {}, layer.name))),
    timeAxis({ x, last, minutes, top, bottom, at }),
    drawn.map((layer, i) => [
      s('rect', { x: right + 8, y: ends[i] - 5, width: 10, height: 10, fill: layer.colour }),
      s('text', { x: right + 23, y: ends[i] + 4, class: 'name' }, counts && at >= start ? `${layer.name} ${short(value(layer, at))}` : layer.name),
    ]));
}
