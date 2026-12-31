// The same army sheet as a Captain. Values come from village/steward/general.
import { byId, renderFields } from '../menu/render.js';
import { sliders } from '../menu/slider.js';
import { chainMarkup } from '../menu/manager.js';
import units from '../menu/units.js';

const states = ['Idle', 'Marching', 'Fighting', 'Joining', 'Your order'];
const [food, , gold] = units.find(row => row[1] === 'Captain')[11];
const name = player => window.aoeDiplomacy?.name(player) ?? `Realm ${player}`;
const send = (...args) => window.aoeBuildings?.command?.(...args);

export function generalPanel(panel) {
  panel.insertAdjacentHTML('beforeend', `<div id="general-tabs" role="tablist" aria-label="General">
    <button id="general-armies" type="button" role="tab">Armies</button>
    <button id="general-trainer" type="button" role="tab">Trainer</button></div>
    <div id="general-sheet">
      <strong id="general-order"></strong>
      <div id="general-roster"><ul id="general-list" aria-label="Captains"></ul>
        <div id="general-campaign"><select id="general-foe" aria-label="Enemy realm"></select>
        <button id="general-defeat" type="button">Defeat</button></div>
      </div>
      <div id="general-form" hidden>
        <div id="general-slider"></div>
        <span id="general-price"></span>
        <button id="general-gather" type="button">Choose gathering point</button>
        <small>Replaces losses at full price. Each new Captain recruits his own soldiers.</small>
      </div>
    </div>`);
  let selected = null, wanted = 0, count = 0, queued = 0, opponents = null;
  const foe = byId('general-foe');
  function quote() {
    const missing = Math.max(0, wanted - count - queued);
    renderFields({ 'general-price': { textContent: `${missing} new · ${missing * food} food · ${missing * gold} gold` } });
  }
  const [slider] = sliders(byId('general-slider'), [{
    label: 'Captains', id: 'general-count', max: 10,
    input(n) { wanted = n; quote(); },
  }]);
  function trainer(on) {
    renderFields({
      'general-armies': { 'aria-selected': !on }, 'general-trainer': { 'aria-selected': on },
      'general-roster': { hidden: on }, 'general-form': { hidden: !on },
    });
  }
  byId('general-armies').onclick = () => trainer(false);
  byId('general-trainer').onclick = () => trainer(true);
  byId('general-gather').onclick = () => send(31, 30 + wanted);
  byId('general-defeat').onclick = () => {
    if (!foe.disabled) send(18, 21, Number(foe.value));
  };
  return values => {
    if (!values) {
      panel.removeAttribute('data-general');
      selected = null;
      return;
    }
    const [, id, target, pending, action, x, y, size] = values;
    if (selected !== id) panel.dataset.general = String(id);
    count = size;
    queued = pending;
    if (selected !== id) {
      selected = id;
      wanted = target || count || 1;
      slider.sync(wanted, true);
      trainer(false);
    }
    const order = ['Idle', `Move to ${x}, ${y}`, '', `Gather at ${x}, ${y}`][action];
    const label = action === 2 ? 'Defeat ' + name(x) : order;
    const rows = [];
    for (let i = 0; i < size; i++) {
      const [captain, soldiers, state, engineer] = values.slice(8 + i * 4, 12 + i * 4);
      rows.push(`<li data-captain="${captain}"><b>#${captain}</b> ${soldiers} men${engineer ? ' + Eng.' : ''}<small>${states[state]}</small></li>`);
    }
    const enemies = values.slice(8 + size * 4);
    if (enemies.join(',') !== opponents) {
      opponents = enemies.join(',');
      const old = foe.value;
      foe.replaceChildren(...Array.from(enemies, p => new Option(name(p), p)));
      if (old && enemies.includes(Number(old))) foe.value = old;
      if (!enemies.length) foe.add(new Option('No known enemy'));
      byId('general-defeat').disabled = foe.disabled = !enemies.length;
    }
    renderFields({
      'captain-chain': { innerHTML: chainMarkup([['Vassal', 'King'], ['Marshal', 'Marshal'], ['General', 'General']]) },
      'general-order': { textContent: `${label} · ${size}${target ? '/' + target : ''} Captains${queued ? ' · ' + queued + ' queued' : ''}` },
      'general-list': { innerHTML: rows.join('') || '<li>Choose Trainer to raise an army.</li>' },
    });
    quote();
  };
}
