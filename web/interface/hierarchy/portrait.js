// The one portrait of a manager or council seat (#2022): parchment, the hero
// art multiplied on it, the DE frame of the role's tier and its medallion.
import { medallion, tierOfRole } from './medallion.js';

export const STATES = ['present', 'speaking', 'listening', 'absent', 'vacant', 'dead'];
const NOTES = { listening: 'listening', absent: 'Absent', vacant: 'Vacant' };

const layer = (className, text) => {
  const node = document.createElement('span');
  node.className = className;
  if (text) node.textContent = text;
  return node;
};

// `image` is the HTML of an imported art icon. Without it, or while it has no
// art, the role medallion stands on the parchment: art is never invented.
export function portrait({ role, image = '', size, state = 'present', badge = true }) {
  const node = layer('portrait');
  node.dataset.state = state;
  node.dataset.tier = tierOfRole(role);
  if (size) node.style.setProperty('--portrait-size', `${size}px`);
  node.append(layer('portrait-ground'));
  if (state !== 'vacant') {
    const picture = layer('portrait-image');
    picture.innerHTML = image;
    const stand = layer('portrait-stand');
    stand.append(medallion(role, 128, { small: false }));
    node.append(picture, stand);
  }
  if (state === 'dead') node.append(layer('portrait-band'));
  node.append(layer('portrait-frame'));
  if (badge && state !== 'vacant') {
    const corner = layer('portrait-badge');
    corner.append(medallion(role, 128, { small: size != null && size * .36 <= 40 }));
    node.append(corner);
  }
  if (NOTES[state]) node.append(layer('portrait-note', NOTES[state]));
  return node;
}
