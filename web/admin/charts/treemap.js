// A whole cut into rectangles as near to squares as they come, the largest first.
import { sum } from '../dom.js';

/** [{ value, … }] with x, y, w and h added, filling width × height. */
export function squares(items, width, height) {
  const rest = items.filter(item => item.value > 0).sort((a, b) => b.value - a.value);
  const scale = (width * height) / sum(rest.map(item => item.value));
  const placed = [];
  let box = { x: 0, y: 0, w: width, h: height };
  const worst = (row, side) => {
    const area = sum(row.map(item => item.value)) * scale;
    return Math.max(...row.map(item => Math.max((side ** 2 * item.value * scale) / area ** 2, area ** 2 / (side ** 2 * item.value * scale))));
  };
  while (rest.length) {
    const side = Math.min(box.w, box.h);
    const row = [rest.shift()];
    while (rest.length && worst([...row, rest[0]], side) <= worst(row, side)) row.push(rest.shift());
    const deep = (sum(row.map(item => item.value)) * scale) / side;
    let along = 0;
    for (const item of row) {
      const long = (item.value * scale) / deep;
      placed.push(box.w >= box.h ? { ...item, x: box.x, y: box.y + along, w: deep, h: long } : { ...item, x: box.x + along, y: box.y, w: long, h: deep });
      along += long;
    }
    box = box.w >= box.h ? { ...box, x: box.x + deep, w: box.w - deep } : { ...box, y: box.y + deep, h: box.h - deep };
  }
  return placed;
}
