// The Palace's six council seats (#2021): one tile each, seated, training or vacant.
import { mountPanel } from '/interface/menu/render.js';
import { id, names, unitKind } from '/interface/menu/catalog.js';
import { portraitArt } from '/interface/ui-art.js';
import { updateButtonTooltip } from '/interface/controls/tooltip.js';
import { portrait } from './portrait.js';

export const SEATS = ['Chancellor', 'Marshal', 'Admiral', 'Spymaster', 'HighChaplain', 'MasterOfCoin'];

// `seated`: unit codes inside the Palace. `queue`: its production queue, head first.
export function seatStates(seated, queue, waiting = false) {
  const inside = new Set(seated.map(unitKind));
  const done = Math.min(1, (queue?.elapsed ?? 0) / Math.max(1, queue?.total ?? 0));
  const queued = new Map((queue?.entries ?? []).map(([low, high, kind], index) =>
    [unitKind(kind), { low, high, percent: index ? null : Math.floor(done * 100) }]));
  return SEATS.map(seat => {
    if (inside.has(seat)) return { seat, state: 'seated', note: 'Seated' };
    const entry = queued.get(seat);
    if (!entry) return { seat, state: 'vacant', note: 'Vacant' };
    const note = entry.percent === null ? 'Queued' : waiting ? 'Needs housing' : `Training ${entry.percent}%`;
    return { seat, state: 'training', entry, note };
  });
}

function tile({ seat, state, note, entry }, building, send) {
  const name = names[seat] ?? seat;
  const node = document.createElement(state === 'seated' ? 'div' : 'button');
  node.className = 'seat-tile';
  node.dataset.seat = seat;
  node.dataset.state = state;
  node.setAttribute('role', 'listitem');
  const face = portrait({ role: seat, image: portraitArt(seat), size: 46,
    state: state === 'vacant' ? 'vacant' : 'present', badge: state === 'seated' });
  const words = [name, note].map((text, i) => {
    const line = document.createElement(i ? 'small' : 'b');
    line.textContent = text;
    return line;
  });
  node.append(face, ...words);
  if (state === 'seated') return node;
  node.type = 'button';
  if (state === 'training') {
    node.title = `Cancel ${name}`;
    node.addEventListener('click', () => send(25, entry.low, building, entry.high, 0));
    return node;
  }
  // A vacant seat trains through the same command as the grid, so price and refusals agree.
  const command = () => document.getElementById('train-' + id(seat));
  node.title = `Train ${name}`;
  // On the way to the shared tooltip, which reads the title as this event passes the document.
  const explain = () => updateButtonTooltip(node, '', command()?.title || `Train ${name}`);
  node.addEventListener('pointerover', explain);
  node.addEventListener('focusin', explain);
  node.addEventListener('click', () => command()?.click());
  return node;
}

export function councilSeats(send) {
  const host = mountPanel('council-seats');
  const rule = document.createElement('p');
  rule.className = 'seat-rule';
  // The seats are all there is of the council so far: the card says so (#2026).
  const now = document.createElement('p');
  now.className = 'seat-rule';
  const list = document.createElement('div');
  list.className = 'seat-list';
  list.setAttribute('role', 'list');
  list.setAttribute('aria-label', 'Council seats');
  host.append(rule, list, now);
  let shown = '', notes = [];
  return (card, progress, seated, queue) => {
    const palace = card.owned && card.count === 1 && card.kind === 'Wonder' && progress >= 1000;
    host.hidden = !palace;
    document.getElementById('selection-content').toggleAttribute('data-council', Boolean(palace));
    if (!palace) { shown = ''; return; }
    const building = card.first.id;
    const seats = seatStates(seated, queue?.id === building ? queue : null, card.task === 'Waiting for housing');
    // Tiles are rebuilt only when a seat changes hands, so a click or focus survives the progress.
    const key = JSON.stringify([building, seats.map(({ state, entry }) => [state, entry?.low, entry?.high])]);
    if (key !== shown) {
      shown = key;
      const filled = seats.filter(seat => seat.state === 'seated').length;
      const next = filled === SEATS.length ? 'nothing left to do here'
        : seats.some(({ state }) => state === 'vacant') ? 'click a vacant seat to train it' : 'wait for the training';
      rule.textContent = `${filled} of ${SEATS.length} seats filled here · ${next}`;
      now.textContent = 'Councillors cannot talk or take orders yet: the council is still being built.';
      rule.title = `${rule.textContent} · the council dies with the Palace`;
      now.title = now.textContent;
      const tiles = seats.map(seat => tile(seat, building, send));
      notes = tiles.map(node => node.querySelector('small'));
      list.replaceChildren(...tiles);
    }
    seats.forEach(({ note }, i) => { if (notes[i].textContent !== note) notes[i].textContent = note; });
  };
}
