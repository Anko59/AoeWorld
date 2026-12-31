// The pieces the chapters are drawn with: big numbers, labelled bars, lines named at their end.
// Sizes follow the width of the page, so text is as big on a phone as on a desktop.
import { h, number, s } from '../dom.js';

export const COLOURS = ['--series-1', '--series-2', '--series-3', '--series-4', '--series-5', '--series-6', '--series-7', '--series-8'];

export const tidy = (n) => (Math.abs(n) < 10 ? n.toLocaleString('en-GB', { maximumFractionDigits: 1 }) : number(n));
export const percent = (part, all) => (all > 0 ? `${Math.round((100 * part) / all)}%` : '–');
export const dated = (day) => new Date(`${day}T12:00:00Z`).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' });
export const sum = (list, of = (x) => x) => list.reduce((all, x) => all + (of(x) ?? 0), 0);

/** Said under every chart of days: what was made alike, and what was not. */
export const ALIKE = 'The first hour of each game, so that longer games do not count more. The game itself, the maps and the AIs changed between days too.';

/** A part that takes the whole width where others stand two abreast. */
export const wide = (node) => {
  node.classList.add('wide');
  return node;
};

/** Bars from a middle of one half: to the right is better, to the left is worse. */
export function around(rows) {
  const reach = Math.max(...rows.map((r) => Math.abs(r.value - 0.5)), 0.01);
  return h('ul', { class: 'bars wide around' }, rows.map((r) => {
    const size = (50 * Math.abs(r.value - 0.5)) / reach;
    const under = r.value < 0.5;
    return h('li', { class: r.muted && 'muted', title: r.title },
      h('span', {}, r.name),
      h('span', { class: 'track' }, h('i', { class: under ? 'under' : null, style: `${under ? 'right' : 'left'}:50%;width:${size}%` })),
      h('b', {}, r.text),
      r.after);
  }));
}

/** One titled part of a chapter. `base` says how many games it rests on. */
export const block = (title, base, ...nodes) =>
  h('section', { class: 'typical' }, h('h2', {}, title), base && h('p', { class: 'quiet' }, base), ...nodes);

export const big = (rows) =>
  h('ul', { class: 'tiles' }, rows.filter(Boolean).map(([value, words, note]) =>
    h('li', {}, h('strong', {}, value), h('span', {}, words), note && h('small', {}, note))));

/** Bars from the left, each with its name and figure. A row with `muted` rests on too little. */
export function bars(rows, { max, extra } = {}) {
  const top = max ?? Math.max(...rows.map((r) => r.value), 0);
  if (!rows.length || !top) return h('p', { class: 'quiet' }, 'Nothing measured yet.');
  return h('ul', { class: `bars${extra ? ' wide' : ''}` }, rows.map((r) =>
    h('li', { class: r.muted && 'muted', title: r.title },
      h('span', {}, r.name),
      h('span', { class: 'track' }, h('i', { style: `width:${Math.max(0.5, (100 * r.value) / top)}%;background:var(${r.colour ?? '--series-1'})` })),
      h('b', {}, r.text ?? tidy(r.value)),
      r.after)));
}

/** A day with fewer games than this is left out of a line. */
export const FEW = 10;

const niceStep = (top) => {
  const raw = top / 4;
  const power = 10 ** Math.floor(Math.log10(raw));
  return [1, 2, 2.5, 5, 10].map((m) => m * power).find((step) => step >= raw);
};
const axisText = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 });

/**
 * Lines over `labels`, each named at its end. `series`: [{name, values, colour}], null for no
 * figure. `words` says what runs along the bottom.
 */
export function lines(label, all, given, { words, format = tidy, zoomed = false } = {}) {
  // Columns nothing was measured in are cut from both ends.
  const known = all.map((_, i) => given.some((l) => l.values[i] !== null));
  const from = Math.max(0, known.indexOf(true));
  const to = known.lastIndexOf(true) + 1;
  const labels = all.slice(from, to);
  // A line that stopped days ago says so beside its name: its end is not where the others end.
  const series = given.map((l) => {
    const values = l.values.slice(from, to);
    return { ...l, values, name: values.at(-1) === null && given.length > 1 ? `${l.name}, none lately` : l.name };
  });
  const box = h('div', { class: 'lines', role: 'img', 'aria-label': label });
  const top = Math.max(...series.flatMap((l) => l.values.filter((v) => v !== null)), 0);
  if (!top || labels.length < 2) return h('p', { class: 'quiet' }, 'Too little measured for a line yet.');
  const draw = (width) => {
    const height = width < 500 ? 220 : 260;
    const narrow = width < 500;
    const left = 38;
    const right = series.length > 1 && !narrow ? Math.min(210, 34 + 7.5 * Math.max(...series.map((l) => l.name.length))) : 28;
    // A share that moves about one half is shown from its own lowest value, not from nothing.
    const least = zoomed ? Math.min(...series.flatMap((l) => l.values.filter((v) => v !== null))) : 0;
    const step = niceStep(top - (zoomed ? least * 0.9 : 0));
    const low = Math.floor(least / step) * step;
    const high = Math.ceil(top / step) * step;
    const x = (i) => left + (i * (width - left - right)) / (labels.length - 1);
    const y = (v) => height - 36 - ((v - low) / (high - low || 1)) * (height - 48);
    const grid = [];
    for (let v = low; v <= high + step / 2; v += step)
      grid.push(s('line', { x1: left, x2: width - right, y1: y(v), y2: y(v), class: 'grid' }),
        s('text', { x: left - 6, y: y(v) + 4, 'text-anchor': 'end', class: 'tick' }, axisText.format(v)));
    const every = Math.max(1, Math.ceil(labels.length / ((width - left - right) / 52)));
    labels.forEach((text, i) => {
      if (i % every === 0) grid.push(s('text', { x: x(i), y: height - 18, 'text-anchor': 'middle', class: 'tick' }, text));
    });
    if (words) grid.push(s('text', { x: left, y: height - 3, class: 'tick' }, words));
    const paths = series.map((line) => {
      let d = '';
      let pen = 'M';
      line.values.forEach((v, i) => {
        if (v === null) pen = 'M';
        else { d += `${pen}${x(i)} ${y(v)}`; pen = 'L'; }
      });
      return s('g', {},
        s('path', { d, fill: 'none', stroke: `var(${line.colour})`, 'stroke-width': 2.5, 'stroke-linejoin': 'round' }),
        line.values.map((v, i) => v !== null && s('circle', { cx: x(i), cy: y(v), r: 4, fill: `var(${line.colour})` },
          s('title', {}, `${line.name}, ${labels[i]}: ${format(v)}`))));
    });
    // Names at the line ends, pushed apart where they would sit on each other.
    const ends = series.length > 1 && !narrow ? series.map((line) => {
      const i = line.values.findLastIndex((v) => v !== null);
      return { line, at: y(line.values[i] ?? 0) };
    }).sort((a, b) => a.at - b.at) : [];
    ends.forEach((end, i) => { end.text = Math.max(end.at, i ? ends[i - 1].text + 15 : 10); });
    // Then pushed up again where the last ones would fall off the bottom.
    for (let i = ends.length - 1, most = height - 46; i >= 0; i -= 1, most -= 15) ends[i].text = Math.min(ends[i].text, most);
    const names = ends.map(({ line, text }) => s('g', {},
      s('rect', { x: width - right + 8, y: text - 5, width: 9, height: 9, rx: 2, fill: `var(${line.colour})` }),
      s('text', { x: width - right + 21, y: text + 4, class: 'name' }, line.name)));
    // A narrow page has no room beside the lines: their names go underneath.
    const below = narrow && series.length > 1 && h('ul', { class: 'legend' }, series.map((line) =>
      h('li', {}, h('i', { class: 'swatch', style: `background:var(${line.colour})` }), line.name)));
    box.replaceChildren(s('svg', { width, height, viewBox: `0 0 ${width} ${height}` }, grid, paths, names), below || '');
  };
  new ResizeObserver(([entry]) => {
    const width = Math.round(entry.contentRect.width);
    if (width) draw(width);
  }).observe(box);
  return box;
}

/** A bar cut into named parts, and its legend. */
export function parts(rows) {
  const total = sum(rows, (r) => r.value);
  if (!total) return null;
  return [
    h('div', { class: 'parts', 'aria-hidden': 'true' }, rows.map((r) => h('i', { style: `flex-grow:${r.value / total};background:var(${r.colour})`, title: `${r.name}: ${percent(r.value, total)}` }))),
    h('ul', { class: 'legend' }, rows.map((r) => h('li', {}, h('i', { class: 'swatch', style: `background:var(${r.colour})` }), h('b', {}, percent(r.value, total)), r.name))),
  ];
}
