// Field heroes on the far view: an army (or a lone officer) that has a leader is
// drawn as the leader's role medallion instead of a unit portrait. Only the
// General exists today; Captain, Abbot, Ranger, Pioneer and Merchant add a charge
// to CHARGES and a metal to ROLE_METAL and reuse everything else.

// Medallion diameter in CSS px by army size tier: under 400, 400-1,499,
// 1,500-4,999 and 5,000+ men.
export const TIERS = [28, 38, 52, 68];
// A dead hero's medallion stays where he fell this long.
export const FALLEN_MS = 60000;
export const tierOf = men => men < 400 ? 0 : men < 1500 ? 1 : men < 5000 ? 2 : 3;
// Other realms' heroes are one tier smaller, never under the first tier.
export const medallionSize = (men, mine) =>
  mine ? TIERS[tierOf(men)] : Math.max(TIERS[0], TIERS[Math.max(0, tierOf(men) - 1)]);
// Tokens of 40 px or less use the lighter disc with the bigger charge.
export const isSmall = size => size <= 40;
export const ringWidth = size => Math.max(3, size * .1);
export const metalOf = (role, mine) => mine ? ROLE_METAL[role] : 'pewter';

const ROLE_METAL = { general: 'bronze' };
// Engraved charges on a 60 x 60 board, as the UI theme's insignia draws them.
const CHARGES = {
  general: '<path d="M30 6l6 8v28h-12V14z" fill="currentColor"/><path d="M17 42h26 M30 44v11" stroke="currentColor" stroke-width="6" stroke-linecap="round"/>',
};
const METAL = { bronze: ['#e6a066', '#6a3a17'], pewter: ['#9a9a96', '#4a4a48'] };
const RASTER = 128;

function svg(role, metal, small) {
  const [hi, lo] = METAL[metal];
  const [light, dark] = small ? ['#7a5e3e', '#3a2814'] : ['#3a2a1a', '#140d07'];
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${RASTER}" height="${RASTER}" viewBox="0 0 60 60">`
    + `<defs><radialGradient id="g" cx="40%" cy="35%"><stop offset="0" stop-color="${light}"/><stop offset="1" stop-color="${dark}"/></radialGradient></defs>`
    + `<circle cx="30" cy="30" r="28" fill="url(#g)" stroke="${hi}" stroke-width="3"/>`
    + (small ? '' : `<circle cx="30" cy="30" r="23.5" fill="none" stroke="${lo}" stroke-width="1.5"/>`)
    + `<g transform="translate(30 30) scale(${small ? .8 : .62}) translate(-30 -32)" style="color:${hi}">${CHARGES[role]}</g></svg>`;
}

// Baked once per role, metal and variant. The ring is drawn per owner colour.
const baked = new Map();
function image(role, metal, small) {
  const key = `${role}:${metal}:${small}`;
  if (!baked.has(key)) {
    const picture = new Image();
    picture.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg(role, metal, small))}`;
    baked.set(key, picture);
  }
  return baked.get(key);
}
const loaded = picture => picture.complete && picture.naturalWidth > 0;

// Resolves once every medallion that can be asked for has decoded.
export const medallionsReady = Promise.all(Object.keys(CHARGES).flatMap(role =>
  Object.keys(METAL).flatMap(metal => [false, true].map(small =>
    image(role, metal, small).decode().catch(() => {})))));

// False until the art is decoded: the caller then keeps drawing the portrait.
export const medallionReady = (role, mine, size) => loaded(image(role, metalOf(role, mine), isSmall(size)));

// A medallion centred on (x, y) in the context's units; `u` is one CSS px.
// `dead` lays the black diagonal band of a fallen hero across it.
export function drawMedallion(context, x, y, size, role, mine, colour, u, dead = false) {
  const R = size / 2 * u, ring = ringWidth(size) * u;
  context.save();
  context.drawImage(image(role, metalOf(role, mine), isSmall(size)), x - R, y - R, 2 * R, 2 * R);
  context.lineWidth = ring; context.strokeStyle = colour;
  context.beginPath(); context.arc(x, y, R - ring / 2, 0, Math.PI * 2); context.stroke();
  if (dead) {
    context.beginPath(); context.arc(x, y, R, 0, Math.PI * 2); context.clip();
    context.lineWidth = size * .16 * u; context.strokeStyle = 'rgba(8,6,4,.92)';
    context.beginPath(); context.moveTo(x + R, y - R); context.lineTo(x - R, y + R); context.stroke();
  }
  context.restore();
}

// The name chip above one of your own heroes: Georgia 10 px on parchment.
export function drawChip(context, x, y, text, rim, u) {
  context.save();
  context.font = `bold ${10 * u}px Georgia,serif`;
  context.textAlign = 'center'; context.textBaseline = 'middle';
  const w = context.measureText(text).width + 10 * u, h = 15 * u;
  context.fillStyle = 'rgba(250,244,228,.94)'; context.fillRect(x - w / 2, y - h / 2, w, h);
  context.lineWidth = 1.5 * u; context.strokeStyle = rim; context.strokeRect(x - w / 2, y - h / 2, w, h);
  context.fillStyle = '#1d140a'; context.fillText(text, x, y + .5 * u);
  context.restore();
}
