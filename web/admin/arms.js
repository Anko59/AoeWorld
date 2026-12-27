// Every realm carries arms: its colour in the game, and a charge from its seat,
// so that it is known in a chart where two colours come close.
import { s } from './dom.js';

const FIELD = 'M2 2H18V11C18 16 14 19 10 21C6 19 2 16 2 11Z';
const CHARGES = [
  'M10 2H18V21H10Z', 'M8 2H12V8H18V12H12V21H8V12H2V8H8Z', 'M10 7L18 14V19L10 12L2 19V14Z', 'M2 2H18V8H2Z',
  'M2 2L18 18V21H2Z', 'M10 5.5a4.5 4.5 0 1 0 .01 0Z', 'M7.5 2H12.5V21H7.5Z', 'M2 2H10V11H2ZM10 11H18V21H10Z',
  'M2 8H18V13H2Z', 'M4 1L10 7.5L16 1L19 4L12.8 10.5L19 17L16 20L10 13.5L4 20L1 17L7.2 10.5L1 4Z', 'M3 2H17L10 18Z',
  'M2 5H18V8H2ZM2 11H18V14H2ZM2 17H18V21H2Z', 'M0 4L4 0L20 16L16 20Z', 'M2 11H18V21H2Z', 'M2 2H18L10 11ZM10 11L20 21H0Z',
  'M5 2H8V21H5ZM12 2H15V21H12Z', 'M10 4L15.5 10.5L10 17L4.5 10.5Z',
];
let drawn = 0;

export function arms(realm, size = 18, at = {}) {
  const field = `arms-${(drawn += 1)}`;
  const dark = Math.floor(realm.id / CHARGES.length) % 2;
  return s('svg', { class: 'arms', viewBox: '0 0 20 23', width: size, height: size * 1.15, role: 'img', 'aria-label': realm.name, ...at },
    s('title', {}, realm.name),
    s('clipPath', { id: field }, s('path', { d: FIELD })),
    s('path', { d: FIELD, fill: realm.colour }),
    s('path', { d: CHARGES[realm.id % CHARGES.length], fill: dark ? '#23201c' : '#f8efda', 'clip-path': `url(#${field})` }),
    s('path', { d: FIELD, fill: 'none', stroke: realm.you ? '#d9a520' : '#2a1c0e', 'stroke-width': realm.you ? 2 : 1 }));
}
