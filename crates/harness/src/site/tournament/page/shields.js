// Every family carries a coat of arms from its place in the list, oldest first,
// so it keeps its arms for good: a colour, a light or dark charge, and the
// charge's shape. Any 36 families in a row differ without their colour, for
// readers who do not tell colours apart; the arms repeat after 288.
import { h, s } from './dom.js';

const COLOURS = 8;
const FIELD = 'M2 2H18V11C18 16 14 19 10 21C6 19 2 16 2 11Z';
/** The charges, drawn past the edge of the field, which cuts them. */
const CHARGES = [
  'M10 2H18V21H10Z',
  'M8 2H12V8H18V12H12V21H8V12H2V8H8Z',
  'M10 7L18 14V19L10 12L2 19V14Z',
  'M2 2H18V8H2Z',
  'M2 2L18 18V21H2Z',
  'M10 5.5a4.5 4.5 0 1 0 .01 0Z',
  'M7.5 2H12.5V21H7.5Z',
  'M2 2H10V11H2ZM10 11H18V21H10Z',
  'M2 8H18V13H2Z',
  'M4 1L10 7.5L16 1L19 4L12.8 10.5L19 17L16 20L10 13.5L4 20L1 17L7.2 10.5L1 4Z',
  'M3 2H17L10 18Z',
  'M2 5H18V8H2ZM2 11H18V14H2ZM2 17H18V21H2Z',
  'M0 4L4 0L20 16L16 20Z',
  'M2 2H18V11C18 16 14 19 10 21C6 19 2 16 2 11ZM5 5V11C5 14 7.5 16.3 10 17.6C12.5 16.3 15 14 15 11V5Z',
  'M2 11H18V21H2Z',
  'M2 2H18L10 11ZM10 11L20 21H0Z',
  'M5 2H8V21H5ZM12 2H15V21H12Z',
  'M10 4L15.5 10.5L10 17L4.5 10.5Z',
];

let order = [];

export function setFamilies(families) {
  order = families.map((family) => family.name);
}

/** What the family at `index` carries: numbers of its colour, tone and charge. */
export function arms(index) {
  const lap = Math.floor(index / CHARGES.length);
  return {
    colour: (index + Math.floor(lap / 2)) % COLOURS,
    tone: (index + lap) % 2,
    charge: index % CHARGES.length,
  };
}

/** The CSS colour of a family. Eight colours serve all: in a chart the arms stand beside it. */
export const colour = (family) => {
  const index = order.indexOf(family);
  return index < 0 ? 'var(--other)' : `var(--series-${arms(index).colour + 1})`;
};

let drawn = 0;

/** The arms of a family; `at` places them inside another drawing. */
export function shield(family, size = 20, at = {}) {
  const index = order.indexOf(family);
  const name = family || 'No family';
  const field = `field-${(drawn += 1)}`;
  const { tone, charge } = arms(Math.max(index, 0));
  return s(
    'svg',
    { class: 'shield', viewBox: '0 0 20 23', width: size, height: size * 1.15, role: 'img', 'aria-label': name, ...at },
    s('title', {}, name),
    s('path', { d: FIELD, fill: colour(family) }),
    index < 0
      ? s('text', { x: 10, y: 14, 'text-anchor': 'middle', class: 'initial' }, name.slice(0, 1).toUpperCase())
      : [
          s('clipPath', { id: field }, s('path', { d: FIELD })),
          s('path', { d: CHARGES[charge], class: tone ? 'charge dark' : 'charge', 'clip-path': `url(#${field})` }),
        ],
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
