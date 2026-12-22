// Every family carries a coat of arms: a colour, and a division of the field
// so that the colour never stands alone. Families come oldest first and keep
// their arms for good; past eight the colour is grey and the initial tells.
import { h, s } from './dom.js';

const SLOTS = 8;
const FIELD = 'M2 2H18V11C18 16 14 19 10 21C6 19 2 16 2 11Z';
const CHARGES = [
  [],
  ['M10 2H18V11C18 16 14 19 10 21Z'],
  ['M2 8H18V13H2Z'],
  ['M10 7L18 14V18L10 11L2 18V14Z'],
  ['M2 2H6L18 14V18L16 18L2 6Z'],
  ['M8 2H12V21H8Z', 'M2 7H18V11H2Z'],
  ['M2 2H18V7H2Z'],
  ['M2 2H10V11H2Z', 'M10 11H18C18 16 14 19 10 21Z'],
];

let order = [];

export function setFamilies(families) {
  order = families.map((family) => family.name);
}

const slot = (family) => {
  const index = order.indexOf(family);
  return index >= 0 && index < SLOTS ? index : -1;
};

/** The CSS colour of a family. */
export const colour = (family) => {
  const index = slot(family);
  return index < 0 ? 'var(--other)' : `var(--series-${index + 1})`;
};

export function shield(family, size = 20) {
  const index = slot(family);
  const name = family || 'No family';
  return s(
    'svg',
    { class: 'shield', viewBox: '0 0 20 23', width: size, height: size * 1.15, role: 'img', 'aria-label': name },
    s('title', {}, name),
    s('path', { d: FIELD, fill: colour(family) }),
    index < 0
      ? s('text', { x: 10, y: 14, 'text-anchor': 'middle', class: 'initial' }, name.slice(0, 1).toUpperCase())
      : CHARGES[index].map((d) => s('path', { d, class: 'charge' })),
    s('path', { d: FIELD, class: 'rim' }),
  );
}

/** An AI's name with its arms, linking to its page. */
export function aiLink(ai, id = ai?.id) {
  if (!ai) return h('span', { class: 'ai' }, id);
  return h(
    'a',
    { class: 'ai', href: `#/ai/${encodeURIComponent(ai.id)}` },
    shield(ai.family),
    h('span', {}, ai.name),
  );
}

export const legend = (names) =>
  h(
    'ul',
    { class: 'legend' },
    names.map((name) => h('li', {}, shield(name, 15), name)),
  );
