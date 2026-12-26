// Names beside the points of a chart, only where they do not cover each other.
import { s } from '../dom.js';

const HIGH = 16;

/** `points`: [{ x, y, r, realm }], the most important first; one without room keeps its hover text. */
export function names(points, { left, right, top, bottom }) {
  const taken = [];
  const free = box => box.x >= left && box.x + box.w <= right && box.y >= top && box.y + HIGH <= bottom
    && !taken.some(other => box.x < other.x + other.w && other.x < box.x + box.w && box.y < other.y + HIGH && other.y < box.y + HIGH);
  return points.map(({ x, y, r, realm }) => {
    const w = realm.name.length * 7.6 + 6;
    const box = [[x + r + 3, y - 8], [x - r - 3 - w, y - 8], [x - w / 2, y - r - 19], [x - w / 2, y + r + 3], [x + r, y - r - 18], [x - w - r, y - r - 18], [x + r, y + r + 2], [x - w - r, y + r + 2]]
      .map(([bx, by]) => ({ x: bx, y: by, w })).find(free);
    if (!box) return null;
    taken.push(box);
    return s('text', { x: box.x + 3, y: box.y + 13, class: realm.you ? 'name you halo' : 'name halo' }, realm.name);
  });
}
