// Lines through the match: one measure of several realms, each ending in its arms.
import { arms } from '../arms.js';
import { ceiling, clock, marks, nothing, s, short } from '../dom.js';

/** Hours along the bottom, and the moment being looked at. */
export function timeAxis({ x, last, minutes, top, bottom, at }) {
  const times = marks(last * minutes);
  const fits = times.length < 2 || x(times[1] / minutes) - x(0) >= 46;
  return [times.slice(fits ? 0 : 1).map(t => s('text', { x: x(t / minutes), y: bottom + 15, 'text-anchor': t ? 'middle' : 'start', class: 'tick' }, clock(t))), at != null && s('line', { x1: x(at), x2: x(at), y1: top, y2: bottom, class: 'now' })];
}

/** The time nobody wrote down, up to where the record begins. */
export const unrecorded = (left, from, top, bottom) => from > left && [
  s('rect', { x: left, y: top, width: from - left, height: bottom - top, class: 'blank' }),
  from - left > 130 && s('text', { x: (left + from) / 2, y: (top + bottom) / 2, 'text-anchor': 'middle', class: 'axis' }, 'not recorded')];

/** As many steps as leave round numbers: thirds of 150, fifths of 250, quarters of 400. */
export const steps = max => ({ 1: 5, 1.5: 3, 2.5: 5, 3: 3, 5: 5, 6: 3 })[+(max / 10 ** Math.floor(Math.log10(max) + 1e-9)).toFixed(2)] ?? 4;

export function gridLines({ y, max, left, right, format = short, parts = steps(max) }) {
  return Array.from({ length: parts + 1 }, (_, i) => (max * i) / parts).map(value => [
    s('line', { x1: left, x2: right, y1: y(value), y2: y(value), class: value ? 'grid' : 'base' }),
    s('text', { x: left - 6, y: y(value) + 4, 'text-anchor': 'end', class: 'tick' }, format(value)),
  ]);
}

/** Places for labels at the wished heights, kept `gap` apart and inside the drawing. */
export function apart(wished, gap, low, high) {
  const order = wished.map((y, i) => [y, i]).sort((a, b) => a[0] - b[0]);
  let last = low - gap;
  for (const one of order) last = one[0] = Math.max(one[0], last + gap);
  let next = high + gap;
  for (const one of order.reverse()) next = one[0] = Math.min(one[0], next - gap);
  return order.sort((a, b) => a[1] - b[1]).map(([y]) => y);
}

/** `lines`: [{ realm | colour, name, values, quiet? }], one value for each step of time. */
export function lineChart(lines, { width, height, minutes, at, format = short, max: fixed, labels = true, empty = 'Nothing recorded yet.' }) {
  if (!lines.some(line => line.values.some(value => value))) return nothing(empty);
  const left = 46, top = 10, bottom = height - 22, right = width - (labels ? 140 : 10);
  const last = lines[0].values.length - 1;
  const max = fixed ?? ceiling(Math.max(...lines.flatMap(line => line.values.map(value => value ?? 0))));
  const x = i => left + ((right - left) * i) / last;
  const y = value => bottom - ((bottom - top) * Math.min(value, max)) / max;
  const path = values => values.map((value, i) => (value == null ? '' : `${i && values[i - 1] != null ? 'L' : 'M'}${x(i).toFixed(1)} ${y(value).toFixed(1)}`)).join('');
  const named = lines.filter(line => !line.quiet);
  const ends = apart(named.map(line => y(line.values.findLast(value => value != null) ?? 0)), 17, top + 4, bottom);
  return s('svg', { width, height, class: 'chart' },
    gridLines({ y, max, left, right, format }),
    timeAxis({ x, last, minutes, top, bottom, at }),
    lines.map(line => s('path', { d: path(line.values), class: line.quiet ? 'line quiet' : 'line', stroke: line.quiet ? null : line.realm?.ink ?? line.colour, 'stroke-dasharray': line.dash })),
    labels && named.map((line, i) => [
      line.realm ? arms(line.realm, 13, { x: right + 8, y: ends[i] - 8 }) : s('rect', { x: right + 8, y: ends[i] - 5, width: 10, height: 10, fill: line.colour }),
      s('text', { x: right + 26, y: ends[i] + 4, class: line.realm?.you ? 'name you' : 'name' }, line.realm?.name ?? line.name),
    ]));
}
