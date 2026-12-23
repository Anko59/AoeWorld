// Soldiers of one General say whose army they are in (#2018). Rust sends
// window.aoeCommander.update([general, soldiers, state]), or [] to hide.
import { byId } from '/interface/menu/render.js';
import { portraitArt } from '/interface/ui-art.js';
import { goOrder } from './card.js';
import { ownTitle } from './civ-titles.js';
import { portrait } from './portrait.js';

const STATES = ['idle', 'marching', 'fighting', 'retreating'];

export function initCommander() {
  const host = Object.assign(document.createElement('button'), {
    type: 'button', id: 'selection-commander', hidden: true,
  });
  const words = document.createElement('span');
  const title = document.createElement('b'), detail = document.createElement('small');
  words.append(title, detail);
  (byId('selection-text') ?? document.body).append(host);
  let shown = '', general = null;
  host.addEventListener('click', () => {
    if (general != null) window.aoeBuildings?.command?.(...goOrder({ unit: general }));
  });
  window.aoeCommander = {
    update(values) {
      const key = values?.length ? Array.from(values).join(',') : '';
      if (key === shown) return;
      shown = key;
      host.hidden = !key;
      if (!key) { general = null; return; }
      const [id, soldiers, state] = values;
      if (id !== general) {
        host.replaceChildren(portrait({ role: 'General', image: portraitArt('General'), size: 34, badge: false }), words);
        general = id;
      }
      title.textContent = `${ownTitle('General')}'s army`;
      detail.textContent = `${soldiers} soldiers · ${STATES[state] ?? STATES[0]}`;
      host.title = 'Select their General';
    },
  };
}
