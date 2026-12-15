import { announceCivilisation } from '/interface/theme/art.js';
import { civilisationEmblem, showEmblem } from '/interface/diplomacy/emblems.js';
import { initPicker } from './picker.js';

const storageKey = 'aoeworld.skirmish-civilisations';
const el = id => document.getElementById(id);
const readChoices = limit => {
  try {
    const saved = JSON.parse(sessionStorage.getItem(storageKey));
    if (Array.isArray(saved)) return saved.slice(0, limit);
  } catch { /* The setup still works without storage. */ }
  return [];
};

export function initSeats(roster) {
  const player = el('start-civilisation');
  if (!player) return null;
  const opponents = el('start-opponents');
  const opponentRows = el('opponent-civilisation-rows');
  const choices = readChoices(Number(opponents.max) + 1);
  const buttons = [];
  const selected = seat => roster.get(choices[seat]);
  const picker = initPicker(choose);

  function draw(seat) {
    const { button, image, name, label } = buttons[seat];
    const civ = selected(seat);
    showEmblem(image, civ);
    name.textContent = civ?.name ?? 'Homeland';
    if (seat === 0) announceCivilisation(civ?.name);
    button.setAttribute('aria-label', label + ' civilisation: ' + name.textContent);
  }
  function bind(button, seat, label) {
    const image = civilisationEmblem();
    if (seat === 0) image.id = 'start-emblem';
    const name = document.createElement('span');
    button.type = 'button';
    button.classList.add('civilisation-choice');
    button.setAttribute('aria-haspopup', 'dialog');
    button.setAttribute('aria-controls', 'civilisation-picker');
    button.replaceChildren(image, name);
    button.addEventListener('click', () => picker.open(seat, button, selected(seat)?.id));
    buttons.push({ button, image, name, label });
    draw(seat);
  }
  function choose(seat, id) {
    choices[seat] = id;
    const era = selected(seat)?.era;
    if (era) {
      for (let i = 0; i < choices.length; i++) {
        const civ = selected(i);
        if (civ && civ.era !== era) choices[i] = null;
      }
    }
    try { sessionStorage.setItem(storageKey, JSON.stringify(choices)); } catch { /* Keep the in-memory choices. */ }
    buttons.forEach((_, index) => draw(index));
  }
  function updateRows() {
    const seats = opponents.disabled ? 0 : Math.max(0, Math.min(Number(opponents.max), Math.trunc(Number(opponents.value))));
    while (opponentRows.children.length > seats) {
      buttons.pop();
      opponentRows.lastElementChild.remove();
    }
    for (let seat = opponentRows.children.length + 1; seat <= seats; seat++) {
      const row = document.createElement('div');
      row.className = 'opponent-civilisation';
      const label = document.createElement('span');
      label.textContent = 'AI opponent ' + seat;
      const button = document.createElement('button');
      bind(button, seat, label.textContent);
      row.append(label, button);
      opponentRows.append(row);
    }
    el('opponent-civilisations').hidden = !seats;
  }

  return {
    load() {
      picker.load([...roster.values()]);
      bind(player, 0, 'Your');
      el('civilisation-setup').hidden = false;
      updateRows();
      const observer = new MutationObserver(updateRows);
      observer.observe(opponents, { attributes: true, attributeFilter: ['disabled', 'max'] });
      opponents.addEventListener('input', updateRows);
    },
    player: () => selected(0)?.id,
    selection(count) {
      const seats = Array.from({ length: count + 1 }, (_, seat) => selected(seat));
      const era = seats.find(Boolean)?.era;
      return seats.map(civ => civ?.era === era ? civ?.id ?? null : null);
    },
  };
}
