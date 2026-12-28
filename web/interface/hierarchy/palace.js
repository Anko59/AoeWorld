// The Palace roster and private audience share the same selection.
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
    ? `Order ${work} yourself through: ${trained.join(', ')}.`
    : `${ownTitle(ranks[0][0])}s cannot be trained yet: order ${work} yourself.`;
  return { duty: `Heads ${work}.`, own };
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
  const rule = element("p", "palace-rule", "Checking advisers…");
  const list = element('ul', 'palace-seats');
  const close = element('form', 'palace-close');
  close.method = 'dialog';
  close.append(element('button', '', 'Close'));
  const audience = councilAudience(dialog, rule);
  dialog.append(title, rule, audience.panel, list, close);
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
    open() { shown = ''; dialog.showModal(); paint(); audience.open(); },
    update(next) {
      seats = next;
      if (next) paint();
      else if (dialog.open) dialog.close();
    },
  };
}

function councilAudience(dialog, rule) {
  const panel = element('section', 'audience');
  panel.hidden = true;
  const form = element('form', 'audience-send');
  const to = element('select');
  to.setAttribute('aria-label', 'Speak to');
  const input = element('input');
  input.maxLength = 256;
  input.placeholder = 'Ask for a report or give an order';
  input.setAttribute('aria-label', 'Message');
  const send = element('button', '', 'Send');
  form.append(to, input, send);
  const ledger = element('div', 'audience-ledger');
  const history = element('div', 'audience-history');
  history.setAttribute('role', 'log');
  const orders = element('div', 'audience-orders');
  ledger.append(history, orders);
  panel.append(form, ledger);
  let timer, last = '', version = 0, pending = false;
  function paint(data) {
    const names = Object.keys(data.seats);
    panel.hidden = !names.length;
    rule.textContent = !data.available ? 'No adviser. The server has no council connection.'
      : !names.length ? 'Train a councillor to begin an audience.'
        : names.map(name => {
          const s = data.seats[name];
          return ownTitle(TRACKS[name].role) + (s.absent ? ' · absent' : s.busy ? ' · thinking' : ' · present');
        }).join('   /   ');
    const key = JSON.stringify(data);
    if (key === last) return;
    last = key;
    const selected = to.value;
    to.replaceChildren(...['All', ...names].map(name => new Option(
      name === 'All' ? 'Whole council' : ownTitle(TRACKS[name].role), name)));
    if (names.includes(selected)) to.value = selected;
    history.replaceChildren(element('h3', '', 'Reports'));
    orders.replaceChildren(element('h3', '', 'Orders and treasury'));
    for (const seat of names) {
      const s = data.seats[seat];
      const title = ownTitle(TRACKS[seat].role);
      history.append(element('h4', '', title));
      for (const text of s.history) history.append(element('p', '', text));
      if (!s.history.length) history.append(element('p', '', 'No reports yet.'));
      const label = element('label', '', title + ' · share ');
      const share = element('input');
      Object.assign(share, { type: 'range', min: 0, max: 100, value: s.share });
      const amount = element('output', '', s.share + '%');
      share.oninput = () => { amount.textContent = share.value + '%'; };
      share.onchange = () => refresh({ seat, share: Number(share.value) });
      label.append(share, amount);
      orders.append(label, element('small', '', 'Spent this minute · ' + s.spent.join(' / ') + ' food, wood, gold, stone'));
      for (const o of s.orders.slice().reverse()) {
        const row = element('p', '', ['#' + o.id, o.actor, o.goal === 'market' ? (o.buy ? 'buy' : 'sell') : o.goal.replaceAll('_', ' '), o.amount || '', o.item, o.place, '·', o.status].filter(Boolean).join(' '));
        row.dataset.status = o.status.split(':')[0];
        const action = (key, text) => {
          const button = element('button', '', text);
          button.type = 'button';
          button.onclick = () => refresh({ seat, [key]: o.id });
          row.append(' ', button);
        };
        if (o.status === 'asks') {
          row.append(' ' + o.cost.join(' / '));
          action('approve', 'Approve');
        }
        if (o.status === 'held by the King') action('release', 'Release');
        if (['asks', 'queued', 'held by the King'].includes(o.status)) action('cancel', o.status === 'asks' ? 'Refuse' : 'Cancel');
        orders.append(row);
      }
    }
    history.scrollTop = history.scrollHeight;
  }
  async function refresh(body = {}) {
    clearTimeout(timer);
    const serial = ++version;
    try {
      const token = localStorage.getItem('aoeworld.resume-token');
      const response = await fetch('/game/council', { method: 'POST',
        headers: { 'Content-Type': 'application/json', 'X-AoeWorld-Controller-Token': token },
        body: JSON.stringify(body), signal: AbortSignal.timeout(6000) });
      if (!response.ok) throw new Error();
      const data = await response.json();
      if (serial !== version || !dialog.open) return;
      paint(data);
      if (body.text && input.value.trim() === body.text) input.value = '';
    } catch {
      if (serial === version) rule.textContent = 'Council unavailable. Check your connection.';
    } finally {
      if (serial === version && dialog.open) {
        pending = send.disabled = false;
        timer = setTimeout(refresh, 2000);
      }
    }
  }
  form.onsubmit = event => {
    event.preventDefault();
    if (!input.value.trim() || pending) return;
    pending = send.disabled = true;
    refresh({ seat: to.value, text: input.value.trim() });
  };
  dialog.addEventListener('close', () => {
    version++;
    clearTimeout(timer);
    input.value = last = '';
    panel.hidden = true;
    rule.textContent = 'Checking advisers…';
  });
  return { panel, open: refresh };
}
