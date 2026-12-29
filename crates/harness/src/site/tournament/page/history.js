// A reset starts a new scale. All shows the gaps and the individual chapters zoom in.
import { timeChart } from './charts.js';
import { h } from './dom.js';
import { colour, legend } from './shields.js';

const day = (t) => new Date(t * 1000).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' });
const chosen = new Map();

export function historyChart(data, label, rows, limit, { perPeriod = 0 } = {}) {
  const resets = data.resets ?? [];
  const starts = [[-Infinity, 'Opening'], ...resets];
  const marks = resets.map(([at, name]) => ({ at, text: name === 'Regraded' ? 'Reset · graded anew' : 'Reset · ' + name }));
  const series = (start, title, until, boundaries) => {
    const lines = rows.flatMap((row) => {
      const points = row.curve.filter(([at]) => at >= start && at < until);
      if (!points.length) return [];
      const family = row.family ?? row.name;
      const [, rating, error = 0] = points.at(-1);
      return [{ name: row.name, family, colour: colour(family), points, score: rating - 1.96 * error }];
    });
    if (!lines.length) return [];
    if (Number.isFinite(until)) lines.sort((a, b) => b.score - a.score);
    const first = Math.min(...lines.map((line) => line.points[0][0]));
    return [{ start, first, title, lines, boundaries }];
  };
  const chapters = starts.flatMap(([at, name], i) =>
    series(at, name, starts[i + 1]?.[0] ?? Infinity, i ? [marks[i - 1]] : []));
  if (!chapters.length) return null;
  const overview = limit && chapters.length > 1;
  if (overview && perPeriod) {
    // Split each AI into independent runs so a former leader keeps its colour only where it led.
    const lines = chapters.flatMap((chapter) => chapter.lines.map((line, place) => ({ ...line, place })));
    chapters.unshift({ title: 'All', lines, boundaries: marks });
  } else if (overview) chapters.unshift(...series(-Infinity, 'All', Infinity, marks));
  const panel = h('div', { class: 'chapter' });
  const switcher = h('div', { class: 'chapters', role: 'group', 'aria-label': 'Rating chapters' });
  const draw = (chapter) => {
    const { lines, boundaries } = chapter;
    const top = new Set();
    for (const [i, line] of lines.entries()) {
      const split = line.place !== undefined;
      line.quiet = split ? line.place >= perPeriod : limit > 0 && i >= limit;
      line.label = !split && limit && !line.quiet ? line.name : null;
      line.winner = line.place === 0;
      if (!line.quiet) top.add(line.family);
    }
    for (const [i, button] of [...switcher.children].entries())
      button.setAttribute('aria-pressed', String(chapters[i] === chapter));
    panel.replaceChildren(...(limit ? [legend([...top])] : []), timeChart(label, lines, { marks: boundaries, band: !limit }));
  };
  if (chapters.length > 1) {
    for (const chapter of chapters) {
      switcher.append(h('button', { type: 'button', onclick: () => {
        chosen.set(label, chapter.title);
        draw(chapter);
      } }, h('b', {}, chapter.title), h('span', {}, chapter.title === 'All' ? 'From the start' : day(chapter.first))));
    }
  }
  draw(chapters.find((c) => c.title === chosen.get(label)) ?? (overview ? chapters[0] : chapters.at(-1)));
  return [switcher, panel];
}
