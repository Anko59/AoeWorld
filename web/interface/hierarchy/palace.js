// The Palace screen (#2027, first step): who sits in each council seat, what the seat does
// for the player today, which managers of its track can be trained, and the button that
// fills an empty seat. Councillors take no orders yet, and the screen says so.
import { portraitArt } from '/interface/ui-art.js';
import { portrait } from './portrait.js';
import { ownTitle } from './civ-titles.js';

// `ranks`: the managers under the seat and where each is trained (null: not in the game yet).
export const TRACKS = {
  Chancellor: { role: 'Chancellor', work: 'the economy and building works',
    ranks: [['Governor', 'Town Center or Castle'], ['Steward', 'Town Center'], ['Vassal', 'Castle']] },
  Marshal: { role: 'Marshal', work: 'the army', ranks: [['General', 'Castle']] },
  Admiral: { role: 'Admiral', work: 'the navy', ranks: [['Captain', null]] },
  Spymaster: { role: 'Spymaster', work: 'scouting', ranks: [['Ranger', 'Stable']] },
  HighChaplain: { role: 'High Chaplain', work: 'the monks', ranks: [['Abbot', 'Monastery']] },
  MasterOfCoin: { role: 'Master of Coin', work: 'trade', ranks: [['Merchant', null]] },
};

export function seatHelp(seat, state) {
  const { work, ranks } = TRACKS[seat];
  const today = state === 'seated' ? 'Seated. Takes no orders yet.'
    : state === 'training' ? 'On the way. Will take no orders yet.'
      : 'Empty. Filling it changes nothing yet.';
  const trained = ranks.filter(([, at]) => at)
    .map(([role, at]) => `${ownTitle(role)} (${at})`);
  const own = trained.length
    ? `Until then, order ${work} yourself through: ${trained.join(', ')}.`
    : `${ownTitle(ranks[0][0])}s cannot be trained yet: order ${work} yourself.`;
  return { duty: `Will head ${work}.`, today, own };
}

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text) node.textContent = text;
  return node;
}

function seatCard({ seat, state, note, blocked }, act) {
  const node = element('li', 'palace-seat');
  node.dataset.seat = seat;
  node.dataset.state = state;
  const face = portrait({ role: seat, image: portraitArt(seat), size: 72,
    state: state === 'vacant' ? 'vacant' : 'present', badge: state === 'seated' });
  const words = element('div', 'palace-words');
  const help = seatHelp(seat, state);
  words.append(element('h3', '', ownTitle(TRACKS[seat].role)), element('p', 'palace-state', note),
    element('p', '', `${help.duty} ${help.today}`), element('p', 'palace-own', help.own));
  if (state !== 'seated') {
    const button = element('button', 'palace-act',
      state === 'training' ? 'Cancel training' : 'Appoint · 1000 gold');
    button.type = 'button';
    button.disabled = Boolean(blocked);
    button.addEventListener('click', act);
    words.append(button);
    if (blocked) words.append(element('p', 'palace-blocked', blocked));
  }
  node.append(face, words);
  return node;
}

// `act(seat)` presses the seat's button. `update` takes the seats of the selected Palace,
// each with a `blocked` reason when it cannot be filled now, or null when the Palace is no
// longer selected.
export function palaceScreen(act) {
  const dialog = element('dialog');
  dialog.id = 'palace-screen';
  dialog.setAttribute('aria-labelledby', 'palace-title');
  const title = element('h2', '', 'The Small Council');
  title.id = 'palace-title';
  const rule = element('p', 'palace-rule', 'The council gives no orders yet: it is still being built. '
    + 'Until then you order your managers yourself. Select one on the map and use the bottom menu.');
  const list = element('ul', 'palace-seats');
  const close = element('form', 'palace-close');
  close.method = 'dialog';
  close.append(element('button', '', 'Close'));
  dialog.append(title, rule, list, close);
  document.body.append(dialog);

  let seats = null, shown = '';
  const paint = () => {
    if (!dialog.open || !seats) return;
    const key = JSON.stringify([ownTitle('Marshal'), seats]);
    if (key === shown) return;
    shown = key;
    const focused = document.activeElement?.closest?.('.palace-seat')?.dataset.seat;
    list.replaceChildren(...seats.map(seat => seatCard(seat, () => act(seat))));
    if (focused) list.querySelector(`[data-seat="${focused}"] .palace-act`)?.focus();
  };
  return {
    open() { shown = ''; dialog.showModal(); paint(); },
    update(next) {
      seats = next;
      if (next) paint();
      else if (dialog.open) dialog.close();
    },
  };
}
