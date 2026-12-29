import { set } from '/interface/dom/update.js';
import { names, onNativeCatalog, unitKind } from '/interface/menu/catalog.js';
import { commandButtons, escapeMarkup } from '/interface/menu/render.js';
import { artReady, entityIcon, icon } from '/interface/ui-art.js';
import { drawPlaces } from '/navigation/cockpit/places.js';

// "Units here" raises an army: a number of men, the mix they are made of and
// the place where they gather. Rust names the men of each kind, the price and
// the food; the server trains them where they can arrive soonest, goes
// on until the order is complete and reports every open order. The units come
// from Rust under the headings it names: all that an owned building trains, of
// every civilisation alike. What an upgrade replaced does not come.
export const reasons = ['', '', 'Feudal Age', '', 'Already queued', 'Food', 'Wood', 'Gold', 'Stone', 'Queue full', 'Under construction', 'Needs building', '', 'Castle Age', 'Unique', 'Imperial Age'];
// What an order waits for by itself is no reason to refuse it.
const trainable = new Set([1, 5, 6, 7, 8, 9]);
const nameOf = code => names[unitKind(code)] ?? 'Units';
const waits = ['', 'waits for food', 'waits for wood', 'waits for gold', 'waits for stone', 'waits for houses', 'no building can train the rest now', 'no route to the gathering place'];
const resources = ['food', 'wood', 'gold', 'stone'];
const KEEP = 'aoeworld.army';
const MOST = 1_000_000;
const HINT = 'Choose the units and their number, set the place, then raise the army.';
const number = value => Math.round(value).toLocaleString('en-US');

function kept() {
  try {
    const { men, mix } = JSON.parse(localStorage.getItem(KEEP));
    const rows = mix.filter(([kind, part]) => Number.isInteger(kind) && kind >= 0 && Number.isInteger(part) && part > 0);
    if (Number.isInteger(men) && men > 0) return { men, mix: rows.map(([kind, part, name]) => [kind, part, name]) };
  } catch { /* Nothing kept yet. */ }
  return { men: 50, mix: [] };
}

export function initProduction(changed = () => {}) {
  const form = document.createElement('section');
  form.id = 'units-here';
  form.setAttribute('aria-label', 'Raise an army');
  form.innerHTML = `<ul id="army-orders" aria-label="Armies being raised" hidden></ul>
    <div class="training-order">
    <button type="button" class="far-act" id="army-again" hidden>Raise another army</button>
    <div class="far-row" role="group" aria-label="Size of the army"><label>Men <input aria-label="Number of men" class="far-input" type="number" min="1" max="${MOST}" step="1"></label><span class="far-counts"></span></div>
    <ul id="army-mix" aria-label="Units of the army"></ul>
    <dl id="army-price"><div><dt>Price</dt><dd data-cost></dd></div><div><dt>Food</dt><dd data-food></dd></div></dl>
    <div class="far-row"><button type="button" class="far-act" id="units-here-destination" aria-pressed="false">Set the place</button><button type="button" class="far-act" id="army-raise">Raise the army</button></div>
    <p id="units-here-status" class="far-status" role="status">${HINT}</p>
    </div><div id="army-units" role="group" aria-label="Unit type"></div>`;
  const part = selector => form.querySelector(selector);
  const count = part('input'), status = part('#units-here-status'), roster = part('#army-units');
  const setPlace = part('#units-here-destination'), raise = part('#army-raise'), again = part('#army-again');
  const mixList = part('#army-mix'), orderList = part('#army-orders'), cost = part('[data-cost]'), food = part('[data-food]');
  let { men, mix } = kept();
  let codes = new Map(), rust = null, place = null, open = [];
  let armed = false, visible = false, available = false, waiting = -1;
  // While an army is raised the form is one button: the orders and the units
  // need the room on a small screen. A new order folds it, a click opens it.
  let folded = false;
  count.value = String(men);
  const keep = () => {
    try { localStorage.setItem(KEEP, JSON.stringify({ men, mix })); } catch { /* It stays for this visit. */ }
  };
  const render = commandButtons();
  // The code of an imported unit means another unit in another match, so its
  // name is kept beside it. A unit this match does not know stays out of sight.
  const chosen = () => mix.filter(([kind, , name]) => names[unitKind(kind)] === name);
  const ready = kind => codes.size === 0 || trainable.has(codes.get(kind));
  const why = kind => ready(kind) ? '' : reasons[codes.get(kind)] || 'No building of yours trains it';
  const cells = new Map();
  function cellOf(kind) {
    if (cells.has(kind)) return cells.get(kind);
    const cell = render({ id: 'units-here-unit-' + kind, label: nameOf(kind), className: 'far-cell' });
    cell.dataset.id = String(kind);
    cell.addEventListener('click', () => {
      mix = chosen();
      const at = mix.findIndex(([own]) => own === kind);
      if (at < 0) mix.push([kind, 1, nameOf(kind)]); else if (!folded) mix.splice(at, 1);
      keep(); fold(false);
    });
    cells.set(kind, cell);
    return cell;
  }
  const presets = [20, 100, 500, 2000].map(n => {
    const chip = Object.assign(document.createElement('button'), { type: 'button', className: 'far-chip', textContent: number(n) });
    chip.addEventListener('click', () => { men = n; count.value = String(n); keep(); draw(); });
    return [n, chip];
  });
  part('.far-counts').append(...presets.map(([, chip]) => chip));

  // The men of each kind, the price and the food, as Rust counts them. It also
  // names what an upgrade made of a kind that was chosen earlier.
  function quote() {
    const own = chosen();
    const values = rust?.quote(men, Uint32Array.from(own.flatMap(([kind, parts]) => [kind, parts]))) ?? [];
    if (values.length < 6 + 2 * own.length) return null;
    const rows = own.map(([, parts], at) => ({ kind: values[6 + 2 * at], men: values[7 + 2 * at], parts }));
    if (rows.some(({ kind }, at) => kind !== own[at][0])) {
      const merged = new Map();
      for (const { kind, parts } of rows) merged.set(kind, (merged.get(kind) ?? 0) + parts);
      mix = Array.from(merged, ([kind, parts]) => [kind, parts, nameOf(kind)]); keep();
      return quote();
    }
    return { cost: values.slice(0, 4), eats: values[4], lasts: values[5], rows };
  }
  let offer = '', shape = '';
  function arrange(labels, members) {
    const held = document.activeElement;
    roster.replaceChildren(...labels.flatMap((label, at) => {
      const title = Object.assign(document.createElement('div'), { className: 'far-group', textContent: label });
      const grid = Object.assign(document.createElement('div'), { className: 'far-grid' });
      grid.append(...members[at].map(cellOf));
      return [title, grid];
    }));
    if (held !== document.activeElement && roster.contains(held)) held.focus();
  }
  function fold(value) { folded = value; draw(); }
  again.addEventListener('click', () => { fold(false); queueMicrotask(() => count.select()); });
  let mixKey = '';
  function drawMix(rows) {
    const key = JSON.stringify([rows, rows.map(({ kind }) => why(kind))]);
    if (key === mixKey) return;
    mixKey = key;
    const held = mixList.contains(document.activeElement) ? document.activeElement.dataset.step : null;
    mixList.innerHTML = rows.map(({ kind, men: own, parts }, at) => {
      const name = escapeMarkup(nameOf(kind)), note = why(kind);
      return `<li data-kind="${unitKind(kind)}">${entityIcon(unitKind(kind))}<span><b>${own === null ? '' : `${number(own)} `}${name}</b>${note ? `<small>${note}</small>` : ''}</span>
        <button type="button" class="far-chip" data-step="${at},-1" aria-label="Fewer ${name}">−</button><i title="Its part of the army">${parts}</i><button type="button" class="far-chip" data-step="${at},1" aria-label="More ${name}">+</button></li>`;
    }).join('');
    if (held) mixList.querySelector(`[data-step="${held}"]`)?.focus();
  }
  mixList.addEventListener('click', event => {
    const step = event.target.closest('[data-step]')?.dataset.step.split(',').map(Number);
    if (!step) return;
    mix = chosen();
    const row = mix[step[0]];
    row[1] += step[1];
    if (row[1] < 1) mix.splice(step[0], 1);
    keep(); draw();
  });
  const minutes = lasts => lasts >= 120 ? `${number(lasts / 60)} hours` : `${lasts < 10 ? lasts.toFixed(1) : number(lasts)} minutes`;
  // Rust often still holds the game when it tells the panel something, and the
  // price is asked from Rust: the panel is drawn once Rust is done.
  let due = null;
  function later(all) {
    if (due === null) queueMicrotask(() => { const whole = due; due = null; if (whole) paint(); else paintBill(); });
    due = due || all;
  }
  const draw = () => later(true), drawBill = () => later(false);
  function paint() {
    const own = new Set(chosen().map(([kind]) => kind));
    for (const [kind] of codes) {
      const note = why(kind), label = nameOf(kind);
      cellOf(kind);
      render({ id: 'units-here-unit-' + kind, label, name: label, icon: ['entity', unitKind(kind)], className: 'far-cell',
        disabled: !available || (!ready(kind) && !own.has(kind)), note, reason: note, pressed: !folded && own.has(kind) });
    }
    for (const [n, chip] of presets) chip.setAttribute('aria-pressed', String(n === men));
    paintBill();
  }
  // The stock changes all the time, the units on offer hardly ever.
  function paintBill() {
    set(again, 'hidden', !folded);
    again.parentElement.toggleAttribute('data-folded', folded);
    if (folded) return;
    const bill = men > 0 && chosen().length ? quote() : null;
    // Without a number the chosen units stay, only their figures are gone.
    drawMix(bill?.rows ?? chosen().map(([kind, parts]) => ({ kind, men: null, parts })));
    const price = !bill ? '–' : resources.map((name, at) => bill.cost[at] ? `<span title="${name}">${icon('resources', name, name)}${number(bill.cost[at])}</span>` : '').join('');
    if (cost.dataset.price !== price) { cost.dataset.price = price; cost.innerHTML = price; }
    set(food, 'textContent', !bill ? '–' : `${number(bill.eats)} a minute · ${bill.lasts < 0 ? 'nobody eats' : bill.lasts === 0 ? 'the stock does not last for all of them' : `food lasts ${minutes(bill.lasts)}`}`);
    set(setPlace, 'textContent', armed ? 'Click the ground…' : place ? 'Change the place' : 'Set the place');
    set(setPlace, 'disabled', !available);
    setPlace.setAttribute('aria-pressed', String(armed));
    set(raise, 'disabled', !available || !place || !bill || waiting >= 0 || chosen().some(([kind]) => !ready(kind)));
  }
  count.addEventListener('input', () => {
    const value = Number(count.value);
    men = Number.isInteger(value) && value > 0 && value <= MOST ? value : 0;
    if (men) keep(); else status.textContent = `Choose a whole number of men up to ${number(MOST)}.`;
    draw();
  });
  function cancel(message) {
    const was = armed;
    armed = false;
    document.documentElement.classList.remove('units-here-armed');
    if (message) status.textContent = message;
    if (was) draw();
  }
  setPlace.addEventListener('click', () => {
    if (armed) { cancel('Order cancelled.'); return; }
    window.aoeBuildings?.command(11, 0);
    armed = true; draw();
    document.documentElement.classList.add('units-here-armed');
    status.textContent = 'Click where the army should gather · Esc or right-click cancels.';
    document.getElementById('scene')?.focus();
  });
  raise.addEventListener('click', () => {
    waiting = rust?.raise(place[0], place[1], men, Uint32Array.from(chosen().flatMap(([kind, parts]) => [kind, parts]))) ?? -1;
    status.textContent = waiting < 0 ? 'The order could not be sent.' : 'Sending the order…';
    draw();
  });
  document.addEventListener('keydown', event => {
    if (armed && event.key === 'Escape') { event.preventDefault(); cancel('Order cancelled.'); }
  });
  document.addEventListener('pointerdown', event => {
    if (armed && event.button === 2 && event.target instanceof Element && event.target.closest('#scene,#minimap-map')) {
      event.preventDefault(); event.stopImmediatePropagation(); cancel('Order cancelled.');
    }
  }, true);
  window.addEventListener('blur', () => cancel());

  const sum = (order, field) => order.lines.reduce((all, line) => all + line[field], 0);
  const say = order => [`${number(sum(order, 'queued'))} in training`, waits[order.waits],
    order.first >= 0 ? `Queued arrivals · first in ~${number(order.first)}s · last in ~${number(order.last)}s` : '',
    order.captains ? `under ${order.captains === 1 ? 'a Captain' : `${order.captains} Captains`}` : ''].filter(Boolean).join(' · ');
  function drawOrders() {
    orderList.hidden = !open.length;
    const nodes = new Map(Array.from(orderList.children, node => [Number(node.dataset.order), node]));
    orderList.replaceChildren(...open.map(order => {
      const node = nodes.get(order.id) ?? Object.assign(document.createElement('li'), { innerHTML:
        '<b></b><progress></progress><small data-kinds></small><small data-state></small><button type="button" class="far-chip" data-go>Show</button><button type="button" class="far-chip" data-cancel>Cancel</button>' });
      const trained = sum(order, 'trained'), wanted = sum(order, 'wanted');
      node.dataset.order = String(order.id);
      set(node.querySelector('b'), 'textContent', `${number(trained)} of ${number(wanted)} trained`);
      const bar = node.querySelector('progress');
      set(bar, 'max', Math.max(1, wanted)); set(bar, 'value', trained);
      set(node.querySelector('[data-kinds]'), 'textContent', order.lines.map(line => `${nameOf(line.kind)} ${number(line.trained)}/${number(line.wanted)}`).join(' · '));
      set(node.querySelector('[data-state]'), 'textContent', say(order));
      return node;
    }));
  }
  orderList.addEventListener('click', event => {
    const id = Number(event.target.closest('li')?.dataset.order), order = open.find(entry => entry.id === id);
    if (!order) return;
    if (event.target.closest('[data-go]')) window.aoeNavigation?.views?.go(order.x, order.y);
    if (event.target.closest('[data-cancel]')) {
      order.ended = true; rust?.cancel(id);
      status.textContent = 'Cancelling: the men in the queues are paid back, the trained ones stay.';
    }
  });
  const redraw = () => { mixKey = ''; draw(); };
  artReady.then(redraw);
  onNativeCatalog(redraw);
  draw();
  return {
    form,
    bind(quoted, raised, cancelled) { rust = { quote: quoted, raise: raised, cancel: cancelled }; draw(); },
    show(value) { visible = value; if (!value) cancel(); },
    ready(value) {
      const same = available === value;
      available = value;
      if (!value) { waiting = -1; cancel(); }
      if (!same) draw(); else if (visible && !form.closest('[hidden]')) drawBill();
    },
    // `labels` are the headings, `rows` holds code, heading and availability of
    // each unit on offer, one heading after the other.
    units(labels, rows) {
      const next = JSON.stringify([labels, Array.from(rows)]);
      if (next === offer) return;
      offer = next;
      codes = new Map();
      const members = labels.map(() => []);
      for (let at = 0; at + 2 < rows.length; at += 3) {
        codes.set(rows[at], rows[at + 2]);
        members[rows[at + 1]].push(rows[at]);
      }
      const layout = JSON.stringify([labels, members]);
      if (layout !== shape) { shape = layout; arrange(labels, members); }
      draw();
    },
    armed: () => visible && armed,
    placed(x, y, inside) {
      cancel();
      if (!inside) { status.textContent = 'That ground is outside the map.'; return; }
      place = [x, y];
      status.textContent = 'The army will gather at the flag.';
      draw(); changed();
    },
    // The server took or refused the order with this number.
    answered(sequence, ok) {
      if (sequence !== waiting) return;
      waiting = -1;
      status.textContent = ok ? `The army of ${number(men)} is being raised.`
        : 'Refused: check the place, the age, the research and that a building can train each unit.';
      if (ok) place = null;
      draw(); changed();
    },
    orders(rows) {
      const before = open;
      open = rows.map(([id, x, y, wait, captains, first, last, ...rest]) => {
        const lines = [];
        for (let at = 0; at + 3 < rest.length; at += 4) lines.push({ kind: rest[at], wanted: rest[at + 1], trained: rest[at + 2], queued: rest[at + 3] });
        return { id, x, y, waits: wait, captains, first, last, lines, ended: before.find(old => old.id === id)?.ended };
      });
      for (const order of before) {
        if (open.some(({ id }) => id === order.id)) continue;
        status.textContent = order.ended ? 'The order is cancelled.' : `The army of ${number(sum(order, 'wanted'))} is complete.`;
      }
      drawOrders(); changed();
      // The orders stand above the form: a new one comes into view.
      if (open.some(({ id }) => !before.some(old => old.id === id))) { fold(true); form.parentElement.scrollTop = 0; }
      else if (!open.length && folded) fold(false);
    },
    // Marks the chosen place and those of the open orders on the far view.
    draw: (context, project, scale) => drawPlaces(context, project, scale, place, open.map(order =>
      ({ x: order.x, y: order.y, trained: sum(order, 'trained'), wanted: sum(order, 'wanted'), waits: waits[order.waits] }))),
    // Another order of the far view takes over; a new world also forgets the place.
    reset(world = false) {
      waiting = world ? -1 : waiting;
      if (world) { place = null; open = []; folded = false; status.textContent = HINT; drawOrders(); changed(); }
      cancel(); draw();
    },
  };
}
