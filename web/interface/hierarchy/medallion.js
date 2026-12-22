// Role medallions (#2022): one engraved charge per manager role on a dark disc,
// shared by the portraits and the far view's map tokens. The paths are the UI
// theme's insignia, drawn on a 60 x 60 board.

// Tier metals as [light, dark]; other realms' managers are pewter.
export const METAL = {
  gold: ['#f1cf73', '#7a5a14'], silver: ['#e4e6ea', '#5d636b'],
  bronze: ['#e6a066', '#6a3a17'], pewter: ['#9a9a96', '#4a4a48'],
};
const COUNCIL = ['chancellor', 'marshal', 'admiral', 'spymaster', 'highchaplain', 'masterofcoin'];
// 'High Chaplain', 'HighChaplain' and 'highchaplain' are one role.
export const roleKey = role => String(role).replaceAll(' ', '').toLowerCase();
export const tierOfRole = role => COUNCIL.includes(roleKey(role)) ? 'gold'
  : roleKey(role) === 'governor' ? 'silver' : 'bronze';
// Tokens of 40 px or less use the lighter disc with the bigger charge.
export const isSmall = size => size <= 40;

export const CHARGES = {
  chancellor: '<path d="M30 14a9 9 0 1 0 0.1 0z M30 31v26 M30 44h8 M30 51h6" fill="none" stroke="currentColor" stroke-width="5" stroke-linecap="round"/>',
  marshal: '<path d="M16 50L44 14 M44 50L16 14" stroke="currentColor" stroke-width="6" stroke-linecap="round"/><circle cx="16" cy="50" r="5" fill="currentColor"/><circle cx="44" cy="50" r="5" fill="currentColor"/>',
  admiral: '<path d="M30 12v38 M18 22h24 M12 38c2 12 12 16 18 16s16-4 18-16" fill="none" stroke="currentColor" stroke-width="5" stroke-linecap="round"/><circle cx="30" cy="11" r="4" fill="none" stroke="currentColor" stroke-width="3"/>',
  spymaster: '<path d="M8 32c8-12 36-12 44 0c-8 12-36 12-44 0z" fill="none" stroke="currentColor" stroke-width="4.5"/><circle cx="30" cy="32" r="7" fill="currentColor"/>',
  highchaplain: '<path d="M30 10v12 M24 16h12" stroke="currentColor" stroke-width="4" stroke-linecap="round"/><path d="M18 52V32c0-6 24-6 24 0v20z" fill="currentColor"/><path d="M30 26v-4" stroke="currentColor" stroke-width="3"/>',
  masterofcoin: '<ellipse cx="30" cy="44" rx="16" ry="6" fill="currentColor"/><ellipse cx="30" cy="35" rx="16" ry="6" fill="currentColor" opacity=".85"/><ellipse cx="30" cy="26" rx="16" ry="6" fill="none" stroke="currentColor" stroke-width="4"/>',
  governor: '<path d="M16 54V24h6v-8h5v8h6v-8h5v8h6v30z" fill="currentColor"/><rect x="26" y="40" width="8" height="14" fill="#1d140a"/>',
  steward: '<path d="M30 54V18 M30 30c-8-2-12-8-12-14 M30 30c8-2 12-8 12-14 M30 40c-8-2-12-8-12-14 M30 40c8-2 12-8 12-14 M22 54h16" fill="none" stroke="currentColor" stroke-width="4" stroke-linecap="round"/>',
  vassal: '<path d="M16 22h22v10H16z" fill="currentColor"/><path d="M27 32v22" stroke="currentColor" stroke-width="6" stroke-linecap="round"/>',
  general: '<path d="M30 6l6 8v28h-12V14z" fill="currentColor"/><path d="M17 42h26 M30 44v11" stroke="currentColor" stroke-width="6" stroke-linecap="round"/>',
  captain: '<circle cx="30" cy="32" r="14" fill="none" stroke="currentColor" stroke-width="4.5"/><path d="M30 10v44 M8 32h44 M15 17l30 30 M45 17L15 47" stroke="currentColor" stroke-width="3.5" stroke-linecap="round"/>',
  abbot: '<path d="M14 18c8-4 12-2 16 2c4-4 8-6 16-2v30c-8-4-12-2-16 2c-4-4-8-6-16-2z" fill="currentColor"/><path d="M30 20v30" stroke="#1d140a" stroke-width="2.5"/>',
  ranger: '<path d="M12 22c10 0 30 6 34 24l6-2-2 10-10-2 4-4C40 34 26 30 12 30z" fill="currentColor"/>',
  merchant: '<path d="M30 12v40 M12 22h36 M20 52h20" stroke="currentColor" stroke-width="4" stroke-linecap="round"/><path d="M12 22l-6 14h12z M48 22l-6 14h12z" fill="currentColor"/>',
  pioneer: '<path d="M18 56V10" stroke="currentColor" stroke-width="5" stroke-linecap="round"/><path d="M20 12h26l-7 9 7 9H20z" fill="currentColor"/>',
  works: '<path d="M10 14h30v12H10z M40 17h9v6h-9z" fill="currentColor"/><path d="M25 26v28" stroke="currentColor" stroke-width="7" stroke-linecap="round"/>',
};
export const ROLES = Object.keys(CHARGES).filter(role => role !== 'works');

// Each gradient needs its own id: a reference into a hidden SVG paints nothing.
let drawn = 0;

// The medallion as SVG text, `px` square. A `ring` colour replaces the metal rim.
export function medallionSvg(role, px, { metal = tierOfRole(role), small = isSmall(px), ring = null } = {}) {
  const [hi, lo] = METAL[metal];
  const [light, dark] = small ? ['#7a5e3e', '#3a2814'] : ['#3a2a1a', '#140d07'];
  const id = `medal-${++drawn}`;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${px}" height="${px}" viewBox="0 0 60 60">`
    + `<defs><radialGradient id="${id}" cx="40%" cy="35%"><stop offset="0" stop-color="${light}"/><stop offset="1" stop-color="${dark}"/></radialGradient></defs>`
    + `<circle cx="30" cy="30" r="28" fill="url(#${id})" stroke="${ring ?? hi}" stroke-width="${ring ? 4 : 3}"/>`
    + (small ? '' : `<circle cx="30" cy="30" r="23.5" fill="none" stroke="${lo}" stroke-width="1.5"/>`)
    + `<g transform="translate(30 30) scale(${small ? .8 : .62}) translate(-30 -32)" style="color:${hi}">${CHARGES[roleKey(role)]}</g></svg>`;
}

// The medallion as an element for the page.
export function medallion(role, size, options) {
  const holder = document.createElement('template');
  holder.innerHTML = medallionSvg(role, size, options);
  return holder.content.firstElementChild;
}

// The medallion as a decoded-on-demand picture for a canvas.
const baked = new Map();
export function medallionImage(role, metal, small) {
  const key = `${role}:${metal}:${small}`;
  if (!baked.has(key)) {
    const picture = new Image();
    picture.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(medallionSvg(role, 128, { metal, small }))}`;
    baked.set(key, picture);
  }
  return baked.get(key);
}
