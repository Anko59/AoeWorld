// Seat medallions on the far view: the shared role art (hierarchy/medallion.js)
// ringed in the owner's colour, and the headcount chip.
import { isSmall, medallionImage as image } from '/interface/hierarchy/medallion.js';

export { isSmall };
export const ringWidth = size => Math.max(3, size * .1);
const loaded = picture => picture.complete && picture.naturalWidth > 0;

// Resolves once every seat medallion has decoded.
export const medallionsReady = Promise.all(['steward', 'vassal', 'works'].map(role =>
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
