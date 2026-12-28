// The charts, drawn as SVG at the width they get. Each figure is redrawn when
// its width changes; every value in a tooltip is also in a table on the page.
import { h, number, s, when } from './dom.js';
import { shield } from './shields.js';

const PAD = { top: 12, right: 12, bottom: 26, left: 46 };

function ticks(low, high, count) {
  const raw = (high - low) / count || 1;
  const power = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 5, 10].map((m) => m * power).find((candidate) => candidate >= raw);
  const out = [];
  for (let at = Math.ceil(low / step) * step; at <= high + step / 1e6; at += step) out.push(at);
  return out;
}

function timeTicks(low, high, count) {
  const steps = [300, 900, 1800, 3600, 7200, 10800, 21600, 43200, 86400, 172800, 604800, 1209600, 2592000];
  const step = steps.find((candidate) => (high - low) / candidate <= count) ?? 7776000;
  // Whole hours and days of the reader's own clock.
  const shift = new Date(low * 1000).getTimezoneOffset() * 60;
  const out = [];
  for (let at = Math.ceil((low - shift) / step) * step + shift; at <= high; at += step) out.push(at);
  return { step, at: out };
}

const clock = (epoch, step) =>
  new Date(epoch * 1000).toLocaleString(
    'en-GB',
    step >= 86400 ? { day: 'numeric', month: 'short' } : { hour: '2-digit', minute: '2-digit' },
  );

const range = (values, room, least) => {
  const low = Math.min(...values);
  const high = Math.max(...values);
  const extra = Math.max((high - low) * room, (least - (high - low)) / 2, 0);
  return [low - extra, high + extra];
};

/** A figure whose drawing follows its width; `draw(width)` gives the plot's nodes. */
function figure(label, draw) {
  const plot = h('div', { class: 'plot' });
  let last = 0;
  new ResizeObserver(([entry]) => {
    const width = Math.round(entry.contentRect.width);
    if (width === last || width === 0) return;
    last = width;
    plot.replaceChildren(...draw(width));
  }).observe(plot);
  return h('figure', { class: 'chart', role: 'group', 'aria-label': label }, plot);
}

const ruler = document.createElement('canvas').getContext('2d');

/** `text`, cut with an ellipsis when it is wider than `room`. */
function fitted(text, room) {
  ruler.font = `13px ${getComputedStyle(document.body).fontFamily}`;
  const wide = (part) => ruler.measureText(part).width;
  if (wide(text) <= room) return text;
  let end = text.length;
  while (end > 1 && wide(`${text.slice(0, end).trimEnd()}…`) > room) end -= 1;
  return `${text.slice(0, end).trimEnd()}…`;
}

function placeTip(tip, x, y, width) {
  tip.hidden = false;
  const left = x + 12 + tip.offsetWidth > width ? x - 12 - tip.offsetWidth : x + 12;
  tip.style.left = `${Math.max(0, left)}px`;
  tip.style.top = `${Math.max(0, y - 12)}px`;
}

/**
 * End labels of the named lines, pushed apart; a leader joins a moved label to its line.
 * Each has the arms of its family, as colours repeat; on a phone they stand alone.
 */
function endLabels(lines, x, y, height, room) {
  const labels = lines
    .filter((line) => line.label && line.points.length)
    .map((line) => ({ line, end: y(line.points.at(-1)[1]), at: 0 }))
    .sort((a, b) => a.end - b.end)
    // The highest ones, as many as there is room for; the pointer names the others.
    .slice(0, Math.floor((height - PAD.top - PAD.bottom) / 16));
  let next = PAD.top + 4;
  for (const label of labels) {
    label.at = Math.max(label.end, next);
    next = label.at + 16;
  }
  const over = next - 16 - (height - PAD.bottom);
  if (over > 0) for (const label of labels) label.at -= over;
  return labels.map(({ line, end, at }) => [
    s('path', { class: 'leader', d: `M${x(line.points.at(-1)[0]) + 6} ${end}L${x.end + 14} ${at}` }),
    shield(line.family, 13, { x: x.end + 16, y: at - 7.5 }),
    room > 0 && s('text', { class: 'end', x: x.end + 34, y: at + 4 }, fitted(line.label, room)),
  ]);
}

/** How the lines of the first, second, … family in one colour are drawn. */
const DASHES = [null, '7 4', '2 4', '12 4 2 4', '12 4 2 4 2 4'];

/** The strokes of the coloured lines: families that share a colour differ in their dashes. */
function strokes(lines) {
  const sharing = new Map();
  for (const { colour, family } of lines.filter((line) => !line.quiet)) sharing.set(colour, (sharing.get(colour) ?? new Set()).add(family));
  return ({ colour, family, quiet }) => (quiet ? null : DASHES[[...sharing.get(colour)].indexOf(family) % DASHES.length]);
}

/**
 * Ratings over time. `lines`: `{ name, family, colour, points: [[epoch, value, error?]], label?, quiet? }`.
 * A quiet line is context in grey; the pointer still names it. `mark`: `{ at, text }`, a moment to know about.
 */
export function timeChart(label, lines, { band = false, mark } = {}) {
  const drawn = lines.filter((line) => line.points.length);
  return figure(label, (width) => {
    const height = width < 520 ? 240 : 320;
    const named = drawn.some((line) => line.label);
    const right = !named ? PAD.right + 4 : width < 520 ? 32 : 206;
    const every = drawn.flatMap((line) => line.points);
    let [from, to] = [Math.min(...every.map((p) => p[0])), Math.max(...every.map((p) => p[0]))];
    if (mark) from = Math.min(from, mark.at);
    if (to - from < 1800) [from, to] = [from - 900, to + 900];
    const spread = every.flatMap((p) => (band ? [p[1] - 1.96 * p[2], p[1] + 1.96 * p[2]] : [p[1]]));
    const [low, high] = range(spread, 0.06, 60);
    const x = (at) => PAD.left + ((at - from) / (to - from)) * (width - PAD.left - right);
    x.end = width - right;
    const y = (value) => PAD.top + ((high - value) / (high - low)) * (height - PAD.top - PAD.bottom);
    const time = timeTicks(from, to, width < 520 ? 4 : 7);
    const tip = h('div', { class: 'tip', hidden: true });
    const ring = s('circle', { class: 'ring', r: 5, visibility: 'hidden' });
    const path = (points) => points.map((p, i) => `${i ? 'L' : 'M'}${x(p[0])} ${y(p[1])}`).join('');
    const stroke = strokes(drawn);
    const ordered = [...drawn].sort((a, b) => Number(b.quiet ?? false) - Number(a.quiet ?? false));

    const show = (event) => {
      const box = svg.getBoundingClientRect();
      const [px, py] = [event.clientX - box.left, event.clientY - box.top];
      let best = null;
      for (const line of drawn)
        for (const point of line.points) {
          const away = Math.hypot(x(point[0]) - px, y(point[1]) - py);
          // A named line wins a near tie with a grey one.
          const cost = away + (line.quiet ? 6 : 0);
          if (!best || cost < best.cost) best = { cost, line, point };
        }
      const { line, point } = best;
      ring.setAttribute('cx', x(point[0]));
      ring.setAttribute('cy', y(point[1]));
      ring.setAttribute('visibility', 'visible');
      tip.replaceChildren(
        h('b', {}, `${number(point[1])}${band ? ` ± ${number(1.96 * point[2])}` : ''}`),
        h('span', {}, line.name),
        h('span', { class: 'quiet' }, when(point[0])),
      );
      placeTip(tip, x(point[0]), y(point[1]), width);
    };
    const hide = () => {
      tip.hidden = true;
      ring.setAttribute('visibility', 'hidden');
    };

    const svg = s(
      'svg',
      { width, height, viewBox: `0 0 ${width} ${height}`, 'aria-hidden': 'true', onpointermove: show, onpointerdown: show, onpointerleave: hide },
      ticks(low, high, 5).map((value) => [
        s('line', { class: 'grid', x1: PAD.left, x2: x.end, y1: y(value), y2: y(value) }),
        s('text', { class: 'axis', x: PAD.left - 8, y: y(value) + 4, 'text-anchor': 'end' }, number(value)),
      ]),
      time.at.map((at) =>
        s('text', { class: 'axis', x: x(at), y: height - 6, 'text-anchor': 'middle' }, clock(at, time.step)),
      ),
      mark &&
        mark.at >= from &&
        mark.at <= to && [
          s('line', { class: 'reset', 'stroke-dasharray': '4 4', x1: x(mark.at), x2: x(mark.at), y1: PAD.top, y2: height - PAD.bottom }),
          s('text', { class: 'axis', x: x(mark.at) + (x(mark.at) < width / 2 ? 6 : -6), y: PAD.top + 10, 'text-anchor': x(mark.at) < width / 2 ? 'start' : 'end' }, mark.text),
        ],
      band &&
        drawn.map((line) => {
          const upper = line.points.map((p) => [p[0], p[1] + 1.96 * p[2]]);
          const lower = line.points.map((p) => [p[0], p[1] - 1.96 * p[2]]).reverse();
          return s('path', { class: 'band', fill: line.colour, d: `${path(upper)}${path(lower).replace('M', 'L')}Z` });
        }),
      ordered.map((line) => [
        s('path', { class: line.quiet ? 'line context' : 'line', stroke: line.quiet ? null : line.colour, 'stroke-dasharray': stroke(line), d: path(line.points) }),
        (!line.quiet || line.points.length === 1) &&
          s('circle', { class: line.quiet ? 'dot context' : 'dot', r: line.quiet ? 2 : 4, fill: line.colour, cx: x(line.points.at(-1)[0]), cy: y(line.points.at(-1)[1]) }),
      ]),
      named && endLabels(drawn, x, y, height, right - 38),
      ring,
    );
    return [svg, tip];
  });
}

/** One scale shared by the rating bars of a table. */
export function strip(ais, reference) {
  const ends = ais.flatMap((ai) => [ai.rating - 1.96 * ai.error, ai.rating + 1.96 * ai.error]);
  const [low, high] = range([...ends, ...(reference ? [reference.rating] : [])], 0.02, 100);
  const at = (value) => `${(100 * (value - low)) / (high - low)}%`;
  return (ai, colour) =>
    h(
      'span',
      { class: 'strip', role: 'img', 'aria-label': `between ${number(ai.rating - 1.96 * ai.error)} and ${number(ai.rating + 1.96 * ai.error)}` },
      reference && h('i', { class: 'today', style: `left:${at(reference.rating)}` }),
      h('i', {
        class: 'bar',
        style: `left:${at(ai.rating - 1.96 * ai.error)};right:calc(100% - ${at(ai.rating + 1.96 * ai.error)});background:${colour}`,
      }),
      h('i', { class: 'point', style: `left:${at(ai.rating)};background:${colour}` }),
    );
}

/** Rows of dots on one rating axis, a tick at each row's median. `rows`: `{ name, dots: [{ value, name, href }], middle }`. */
export function dotRows(label, rows) {
  const values = rows.flatMap((row) => row.dots.map((dot) => dot.value));
  return figure(label, (width) => {
    const lane = 56;
    const height = rows.length * lane + PAD.bottom;
    const [low, high] = range(values, 0.05, 100);
    const x = (value) => 10 + ((value - low) / (high - low)) * (width - 20);
    const tip = h('div', { class: 'tip', hidden: true });
    const show = (dot, y) => () => {
      tip.replaceChildren(h('b', {}, number(dot.value)), h('span', {}, dot.name));
      placeTip(tip, x(dot.value), y, width);
    };
    const hide = () => {
      tip.hidden = true;
    };
    const svg = s(
      'svg',
      { width, height, viewBox: `0 0 ${width} ${height}` },
      ticks(low, high, width < 520 ? 4 : 8).map((value) => [
        s('line', { class: 'grid', x1: x(value), x2: x(value), y1: 0, y2: height - PAD.bottom }),
        s('text', { class: 'axis', x: x(value), y: height - 6, 'text-anchor': 'middle' }, number(value)),
      ]),
      rows.map((row, i) => {
        const y = i * lane + 36;
        return [
          s('text', { class: 'end', x: 0, y: i * lane + 16 }, fitted(row.name, width - 4)),
          row.dots.map((dot) =>
            s(
              'a',
              { href: dot.href, 'aria-label': `${dot.name}, ${number(dot.value)}`, onpointerenter: show(dot, y), onfocus: show(dot, y), onpointerleave: hide, onblur: hide },
              s('circle', { class: 'hit', r: 12, cx: x(dot.value), cy: y }),
              s('circle', { class: 'dot', r: 5, fill: dot.colour, cx: x(dot.value), cy: y }),
            ),
          ),
          row.dots.length > 1 && s('line', { class: 'middle', x1: x(row.middle), x2: x(row.middle), y1: y - 11, y2: y + 11 }),
        ];
      }),
    );
    return [svg, tip];
  });
}

/** Rating against decision cost (log scale). `dots`: `{ x, y, error?, name, href, best }`; the best ones are named. */
export function costChart(label, dots, formatX) {
  return figure(label, (width) => {
    const height = width < 520 ? 260 : 320;
    const logs = dots.map((dot) => Math.log10(dot.x));
    const [left, rightEnd] = range(logs, 0.08, 0.4);
    const [low, high] = range(dots.flatMap((dot) => [dot.y - (dot.error ?? 0), dot.y + (dot.error ?? 0)]), 0.1, 100);
    const x = (value) => PAD.left + ((Math.log10(value) - left) / (rightEnd - left)) * (width - PAD.left - PAD.right);
    const y = (value) => PAD.top + ((high - value) / (high - low)) * (height - PAD.top - PAD.bottom);
    const marks = [];
    for (let power = Math.floor(left); power <= rightEnd; power += 1)
      for (const m of [1, 2, 5]) if (Math.log10(m) + power >= left && Math.log10(m) + power <= rightEnd) marks.push(m * 10 ** power);
    const tip = h('div', { class: 'tip', hidden: true });
    const rating = (dot) => `${number(dot.y)}${dot.error > 0 ? ` ± ${number(dot.error)}` : ''}`;
    const show = (dot) => () => {
      tip.replaceChildren(h('b', {}, `${rating(dot)} at ${formatX(dot.x)}`), h('span', {}, dot.name));
      placeTip(tip, x(dot.x), y(dot.y), width);
    };
    const hide = () => {
      tip.hidden = true;
    };
    const taken = [];
    const name = (dot) => {
      const text = fitted(dot.name, width / 3);
      ruler.font = `13px ${getComputedStyle(document.body).fontFamily}`;
      const wide = ruler.measureText(text).width;
      const end = x(dot.x) + 10 + wide > width;
      const box = { x: end ? x(dot.x) - 10 - wide : x(dot.x) + 10, y: y(dot.y) + 4 };
      // A name that would cover another stays in the tooltip and the ranking.
      if (taken.some((t) => Math.abs(t.y - box.y) < 14 && box.x < t.x + t.wide && t.x < box.x + wide)) return null;
      taken.push({ ...box, wide });
      return s('text', { class: 'end', x: box.x, y: box.y }, text);
    };
    const svg = s(
      'svg',
      { width, height, viewBox: `0 0 ${width} ${height}` },
      ticks(low, high, 5).map((value) => [
        s('line', { class: 'grid', x1: PAD.left, x2: width - PAD.right, y1: y(value), y2: y(value) }),
        s('text', { class: 'axis', x: PAD.left - 8, y: y(value) + 4, 'text-anchor': 'end' }, number(value)),
      ]),
      marks.map((value) => s('text', { class: 'axis', x: x(value), y: height - 6, 'text-anchor': 'middle' }, formatX(value))),
      [...dots]
        .sort((a, b) => Number(a.best) - Number(b.best))
        .map((dot) =>
          s(
            'a',
            { href: dot.href, 'aria-label': `${dot.name}, ${rating(dot)}, ${formatX(dot.x)}`, onpointerenter: show(dot), onfocus: show(dot), onpointerleave: hide, onblur: hide },
            dot.error > 0 &&
              s('line', { class: dot.best ? 'spread' : 'spread context', x1: x(dot.x), x2: x(dot.x), y1: y(dot.y - dot.error), y2: y(dot.y + dot.error) }),
            s('circle', { class: 'hit', r: 12, cx: x(dot.x), cy: y(dot.y) }),
            s('circle', { class: dot.best ? 'dot' : 'dot context', r: 5, fill: 'var(--series-1)', cx: x(dot.x), cy: y(dot.y) }),
          ),
        ),
      dots.filter((dot) => dot.best).map(name),
    );
    return [svg, tip];
  });
}
