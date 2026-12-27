// Small helpers of the overseer's page: elements, numbers and game time.
const SVG = 'http://www.w3.org/2000/svg';

function fill(node, attributes, children) {
  for (const [name, value] of Object.entries(attributes ?? {})) {
    if (value === undefined || value === null || value === false) continue;
    if (name.startsWith('on')) node.addEventListener(name.slice(2), value);
    else node.setAttribute(name, value === true ? '' : String(value));
  }
  for (const child of children.flat(Infinity)) {
    if (child === undefined || child === null || child === false) continue;
    node.append(child instanceof Node ? child : String(child));
  }
  return node;
}

export const h = (tag, attributes, ...children) => fill(document.createElement(tag), attributes, children);
export const s = (tag, attributes, ...children) => fill(document.createElementNS(SVG, tag), attributes, children);

const grouped = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 });
export const whole = value => (value == null ? '–' : grouped.format(value));

/** 1,234 stays; 12,345 is 12.3k; 4,100,000 is 4.1M. */
export function short(value) {
  if (value == null) return '–';
  const size = Math.abs(value);
  if (size >= 1e6) return `${+(value / 1e6).toFixed(size >= 1e7 ? 0 : 1)}M`;
  if (size >= 1e4) return `${+(value / 1e3).toFixed(size >= 1e5 ? 0 : 1)}k`;
  return grouped.format(value);
}

/** Minutes of game time as 3:54. */
export function clock(minutes) {
  const full = Math.floor(minutes + 1e-6); // steps of time do not end on a whole minute exactly
  return `${Math.floor(full / 60)}:${String(full % 60).padStart(2, '0')}`;
}
/** Moments for the marks of a time axis over `minutes` of the game: at most nine, at round distances. */
export function marks(minutes) {
  const step = [1, 2, 5, 10, 30, 60, 120, 240].find(one => minutes / one <= 8) ?? 480;
  return Array.from({ length: Math.floor(minutes / step) + 1 }, (_, i) => i * step);
}
/** A name in at most so many letters. */
export const cut = (name, letters) => (name.length > letters ? `${name.slice(0, letters - 1).trimEnd()}…` : name);
/** One town, two towns. */
export const plural = (count, one, more = `${one}s`) => `${whole(count)} ${count === 1 ? one : more}`;
const parts = colour => (colour.match(/^rgb\((\d+),\s*(\d+),\s*(\d+)\)$/) ?? []).slice(1).map(Number);
/** Whether dark writing reads better on this colour. */
export function light(colour) {
  const [r, g, b] = parts(colour);
  return r * 0.299 + g * 0.587 + b * 0.114 > 150;
}
/** The colour as a line on parchment: a light one gets a darker tone of itself. */
export const inked = colour => (light(colour) ? `rgb(${parts(colour).map(part => Math.round(part * 0.62)).join(',')})` : colour);
export const sum = list => list.reduce((total, value) => total + (value ?? 0), 0);
/** `part` of `all` in hundredths; nothing of nothing is nothing. */
export const percent = (part, all) => (all ? (100 * part) / all : 0);
export const clamp = (value, low, high) => Math.max(low, Math.min(high, value));

/** A round number at or above `value`, for the top of an axis. */
export function ceiling(value) {
  if (!(value > 0)) return 1;
  const base = 10 ** Math.floor(Math.log10(value));
  return base * [1, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10].find(step => value <= base * step * 1.0001);
}

/** What a display says at a moment that has nothing to show. */
export const nothing = text => h('p', { class: 'nothing' }, text);

export const panel = (title, note, ...content) =>
  h('section', { class: 'panel' }, h('header', {}, h('h2', {}, title), note && h('p', {}, note)), ...content);

/** A place for a drawing that is drawn again whenever its size changes. */
export function plot(draw, name = '') {
  const box = h('div', { class: `plot ${name}` });
  let size = '';
  const paint = () => {
    const { clientWidth: width, clientHeight: height } = box;
    if (!width || !height || size === `${width}x${height}`) return;
    size = `${width}x${height}`;
    box.replaceChildren(draw(width, height));
  };
  new ResizeObserver(paint).observe(box);
  return box;
}
