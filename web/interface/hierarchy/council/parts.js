// The Palace roster and private audience share the same selection.
import { portraitArt } from '/interface/ui-art.js';
import { portrait } from '../portrait.js';
import { ownTitle } from '../civ-titles.js';

// `ranks`: the managers under the seat and where each is trained (null: not in the game yet).
export const TRACKS = {
  Chancellor: { role: 'Chancellor', work: 'the economy and building works',
    ranks: [['Governor', 'Town Center or Castle'], ['Steward', 'Town Center'], ['Vassal', 'Castle']] },
  Marshal: { role: 'Marshal', work: 'the army', ranks: [['Captain', 'Castle']] },
  HighAdmiral: { role: 'High Admiral', work: 'the navy', ranks: [['Admiral', null]] },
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

export function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text) node.textContent = text;
  return node;
}


export const title = seat => ownTitle(TRACKS[seat].role);
export const face = (seat, size, state) => portrait({ role: seat, image: portraitArt(seat), size, state });
export function button(text, click) {
  const b = element('button', '', text);
  b.type = 'button';
  b.onclick = click;
  return b;
}

export function budget(seat, data, refresh) {
  const s = data.seats[seat];
  const share = s?.share ?? ({ Marshal: 30, Chancellor: 40 }[seat] ?? 10);
  const label = element('label', 'seat-budget', 'Share ');
  const slider = element('input');
  Object.assign(slider, { type: 'range', min: 0, max: 100, value: share, disabled: !s });
  slider.setAttribute('aria-label', title(seat) + ' share');
  const amount = element('output', '', share + '%');
  slider.oninput = () => { amount.textContent = slider.value + '%'; };
  slider.onchange = () => refresh({ seat, share: Number(slider.value) });
  label.append(slider, amount);
  // Admission tests each resource independently. The tightest one limits this seat.
  const used = Math.max(0, ...(s?.spent ?? []).map((n, i) =>
    n ? Math.ceil(n * 10000 / ((data.stock?.[i] * share) || 1)) : 0));
  const bar = element('span', 'seat-use');
  const fill = element('span');
  fill.style.width = Math.min(100, used) + '%';
  if (used > 80) fill.className = 'near-limit';
  bar.append(fill);
  label.append(element('span', '', 'Used'), bar);
  label.title = 'Spent this minute · ' + (s?.spent ?? [0,0,0,0]).join(' / ') + ' food, wood, gold, stone';
  return label;
}
