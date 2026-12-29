import { id } from '../menu/catalog.js';
import managers from '../menu/manager-icons.js';

const appointments = new Set(Object.keys(managers).map(role => 'train-' + id(role)));

/** The cue names of a pressed button, the most particular first:
 *  click-market-buy-wood, click-market-buy, click-market, click. */
export function buttonCues(button) {
  if (appointments.has(button.id)) return ['appoint', 'click'];
  if (button.closest('#diplomacy-rows') && button.type === 'button' && button.textContent === 'Send') return ['tribute', 'click'];
  const names = [];
  for (let name = button.id; name; name = name.slice(0, Math.max(0, name.lastIndexOf('-')))) names.push('click-' + name);
  if (button.getAttribute('role') === 'tab') names.push('click-tab');
  return [...names, 'click'];
}
