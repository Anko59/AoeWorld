// Each panel owns its axes. A reset is the first point on the new scale.
import { timeChart } from './charts.js';
import { h } from './dom.js';
import { colour, legend } from './shields.js';

const day = (t) => new Date(t * 1000).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' });
const chosen = new Map();

export function historyChart(data, label, rows, limit) {
  const resets = data.resets ?? [];
  const starts = [[-Infinity, 'Opening'], ...resets];
  const chapters = starts.flatMap(([start, title], i) => {
    const until = starts[i + 1]?.[0] ?? Infinity;
    const lines = rows.flatMap((row) => {
      const points = row.curve.filter(([at]) => at >= start && at < until);
      if (!points.length) return [];
      const family = row.family ?? row.name;
      const [, rating, error = 0] = points.at(-1);
      return [{ name: row.name, family, colour: colour(family), points, score: rating - 1.96 * error }];
    });
    if (!lines.length) return [];
    if (i < resets.length) lines.sort((a, b) => b.score - a.score);
    const first = Math.min(...lines.map((line) => line.points[0][0]));
    return [{ start, first, title, lines }];
  });
  if (!chapters.length) return null;
  const panel = h('div', { class: 'chapter' });
  const switcher = h('div', { class: 'chapters', role: 'group', 'aria-label': 'Rating chapters' });
  const draw = (chapter) => {
    const { start, title, lines } = chapter;
    const top = new Set(lines.slice(0, limit).map((line) => line.family));
    for (const [i, line] of lines.entries()) {
      line.quiet = limit > 0 && i >= limit;
      line.label = limit && !line.quiet ? line.name : null;
    }
    for (const [i, button] of [...switcher.children].entries())
      button.setAttribute('aria-pressed', String(chapters[i] === chapter));
    const mark = Number.isFinite(start) && { at: start, text: title === 'Regraded' ? 'Reset · graded anew' : 'Reset · ' + title };
    panel.replaceChildren(...(limit ? [legend([...top])] : []), timeChart(label, lines, { mark, band: !limit }));
  };
  if (chapters.length > 1) {
    for (const chapter of chapters) {
      switcher.append(h('button', { type: 'button', onclick: () => {
        chosen.set(label, chapter.start);
        draw(chapter);
      } }, h('b', {}, chapter.title), h('span', {}, day(chapter.first))));
    }
  }
  draw(chapters.find((c) => c.start === chosen.get(label)) ?? chapters.at(-1));
  return [switcher, panel];
}
