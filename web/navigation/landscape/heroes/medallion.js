// Field heroes on the far view: an army (or a lone officer) that has a leader is
// drawn as the leader's role medallion instead of a unit portrait. Only the
// General exists today; Captain, Abbot, Ranger, Pioneer and Merchant add a metal
// to ROLE_METAL and reuse everything else.

import { isSmall, medallionImage as image } from '/interface/hierarchy/medallion.js';

export { isSmall };
// Medallion diameter in CSS px by army size tier: under 400, 400-1,499,
// 1,500-4,999 and 5,000+ men.
export const TIERS = [28, 38, 52, 68];
// A dead hero's medallion stays where he fell this long.
export const FALLEN_MS = 60000;
export const tierOf = men => men < 400 ? 0 : men < 1500 ? 1 : men < 5000 ? 2 : 3;
// Other realms' heroes are one tier smaller, never under the first tier.
export const medallionSize = (men, mine) =>
  mine ? TIERS[tierOf(men)] : Math.max(TIERS[0], TIERS[Math.max(0, tierOf(men) - 1)]);
export const ringWidth = size => Math.max(3, size * .1);
export const metalOf = (role, mine) => mine ? ROLE_METAL[role] : 'pewter';

const ROLE_METAL = { general: 'bronze' };
const loaded = picture => picture.complete && picture.naturalWidth > 0;

// Resolves once every medallion that can be asked for has decoded.
export const medallionsReady = Promise.all(Object.keys(ROLE_METAL).flatMap(role =>
  [ROLE_METAL[role], 'pewter'].flatMap(metal => [false, true].map(small =>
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
