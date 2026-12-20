// Seat medallions: the UI theme's insignia as client art. Same API as the hero
// medallions (heroes/medallion.js of #2008) so the two fold into one module:
// `drawMedallion(context, x, y, size, role, mine, colour, u)` and `drawChip`.
// The SVG is baked once per role, metal and variant; the ring is drawn per owner.
export const isSmall = size => size <= 40;
export const ringWidth = size => Math.max(3, size * .1);
const METAL = { bronze: ['#e6a066', '#6a3a17'], pewter: ['#9a9a96', '#4a4a48'] };
// Engraved charges on a 60 x 60 board.
const CHARGES = {
  steward: '<path d="M30 54V20 M17 10v12c0 7 6 11 13 11s13-4 13-11V10 M30 6v18" fill="none" stroke="currentColor" stroke-width="5.5" stroke-linecap="round" stroke-linejoin="round"/>',
  vassal: '<path d="M12 52V16h9v7h5v-7h8v7h5v-7h9v36z" fill="currentColor"/><path d="M26 52V40a4 4 0 0 1 8 0v12z" fill="#1d140a"/>',
  works: '<path d="M10 14h30v12H10z M40 17h9v6h-9z" fill="currentColor"/><path d="M25 26v28" stroke="currentColor" stroke-width="7" stroke-linecap="round"/>',
};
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

// Resolves once every seat medallion has decoded.
export const medallionsReady = Promise.all(Object.keys(CHARGES).map(role =>
  image(role, 'bronze', true).decode().catch(() => {})));

// A medallion centred on (x, y) in the context's units; `u` is one CSS px.
// Until the art has decoded a plain bronze disc stands in.
export function drawMedallion(context, x, y, size, role, mine, colour, u) {
  const R = size / 2 * u, ring = ringWidth(size) * u;
  const picture = image(role, mine ? 'bronze' : 'pewter', isSmall(size));
  context.save();
  if (loaded(picture)) context.drawImage(picture, x - R, y - R, 2 * R, 2 * R);
  else {
    context.beginPath(); context.arc(x, y, R, 0, Math.PI * 2);
    context.fillStyle = '#5a4128'; context.fill();
  }
  context.lineWidth = ring; context.strokeStyle = colour;
  context.beginPath(); context.arc(x, y, R - ring / 2, 0, Math.PI * 2); context.stroke();
  context.restore();
}

// A chip centred on (x, y): Georgia bold 10 px, dark pill, gold rim.
export function drawChip(context, x, y, text, width, rim, u) {
  const w = width * u, h = 15 * u;
  context.save();
  context.font = `bold ${10 * u}px Georgia,serif`;
  context.textAlign = 'center'; context.textBaseline = 'middle';
  context.beginPath(); context.roundRect(x - w / 2, y - h / 2, w, h, h / 2);
  context.fillStyle = 'rgba(30,20,10,.92)'; context.fill();
  context.lineWidth = 1.5 * u; context.strokeStyle = rim; context.stroke();
  context.fillStyle = '#f3dfae'; context.fillText(text, x, y + .5 * u);
  context.restore();
}
