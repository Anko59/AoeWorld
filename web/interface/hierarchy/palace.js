// The Palace screen (#2027, first step): who sits in each council seat, what the seat will
// head, and which managers of its track the player orders meanwhile. Councillors take no
// orders yet, so the screen says so once and sells no seat; training can be cancelled.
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

export function seatHelp(seat) {
  const { work, ranks } = TRACKS[seat];
  const trained = ranks.filter(([, at]) => at)
    .map(([role, at]) => `${ownTitle(role)} (${at})`);
  const own = trained.length
    ? `Until then, order ${work} yourself through: ${trained.join(', ')}.`
    : `${ownTitle(ranks[0][0])}s cannot be trained yet: order ${work} yourself.`;
  return { duty: `Will head ${work}.`, own };
}

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text) node.textContent = text;
  return node;
}

function seatCard({ seat, state, note }, act) {
  const node = element('li', 'palace-seat');
  node.dataset.seat = seat;
  node.dataset.state = state;
  const face = portrait({ role: seat, image: portraitArt(seat), size: 72,
    state: state === 'vacant' ? 'vacant' : 'present', badge: state === 'seated' });
  const words = element('div', 'palace-words');
  const help = seatHelp(seat);
  words.append(element('h3', '', ownTitle(TRACKS[seat].role)), element('p', 'palace-state', note),
    element('p', '', help.duty), element('p', 'palace-own', help.own));
  if (state === 'training') {
    const button = element('button', 'palace-act', 'Cancel training');
    button.type = 'button';
    button.addEventListener('click', act);
    words.append(button);
  } else if (state === 'vacant') words.append(element('p', 'palace-opens', 'Train from the Palace panel'));
  node.append(face, words);
  return node;
}

// `cancel(seat)` cancels the seat's training. `update` takes the seats of the selected
// Palace, or null when the Palace is no longer selected.
export function palaceScreen(cancel) {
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

  let seats = null, shown = '', notes = [];
  const paint = () => {
    if (!dialog.open || !seats) return;
    // Cards are rebuilt only when a seat changes hands, so a click or focus survives the progress.
    const key = JSON.stringify([ownTitle('Marshal'),
      seats.map(({ state, entry }) => [state, entry?.low, entry?.high])]);
    if (key !== shown) {
      shown = key;
      const focused = document.activeElement?.closest?.('.palace-seat')?.dataset.seat;
      const cards = seats.map(seat => seatCard(seat, () => cancel(seat)));
      notes = cards.map(card => card.querySelector('.palace-state'));
      list.replaceChildren(...cards);
      // Focus must stay in the dialog when the focused button is gone.
      if (focused) (list.querySelector(`[data-seat="${focused}"] .palace-act`) ?? close.firstChild).focus();
    }
    seats.forEach(({ note }, i) => { if (notes[i].textContent !== note) notes[i].textContent = note; });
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
