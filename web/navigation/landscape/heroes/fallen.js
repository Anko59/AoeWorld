// Your Generals that died: a portrait with a black band stays where each fell
// for a minute.
import { actorColour } from '/minimap.js';
import { kindSprite } from '/interface/ui-art.js';
import { drawPortraitToken } from '/navigation/landscape/units.js';

export const FALLEN_MS = 60000;
const SIZE = 34;

export function initFallen(changed) {
  let graves = [];
  return {
    add(x, y) {
      if (!Number.isFinite(x) || !Number.isFinite(y)) return;
      const now = performance.now();
      // The close view draws no graves: old ones go here as well.
      graves = graves.filter(grave => grave.until > now);
      graves.push({ x, y, until: now + FALLEN_MS });
      changed();
      setTimeout(changed, FALLEN_MS + 50);
    },
    reset() { graves = []; },
    // `at` gives the place of a tile in the context's CSS px.
    draw(context, at, colour) {
      const now = performance.now();
      graves = graves.filter(grave => grave.until > now);
      for (const grave of graves) {
        const [x, y] = at(grave);
        drawPortraitToken(context, x, y, SIZE, 0, actorColour(colour), kindSprite('General'));
        context.lineWidth = 5; context.strokeStyle = 'rgba(8,6,4,.92)'; context.lineCap = 'butt';
        context.beginPath(); context.moveTo(x + SIZE / 2, y - SIZE * .42); context.lineTo(x - SIZE / 2, y + SIZE * .42); context.stroke();
      }
      return graves.length;
    },
  };
}
