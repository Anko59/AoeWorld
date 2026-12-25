import { set } from '/interface/dom/update.js';
import { names, trainingKinds } from '/interface/menu/catalog.js';
import { commandButtons } from '/interface/menu/render.js';
import { artReady, entityIcon, icon } from '/interface/ui-art.js';
import { drawPlaces } from '/navigation/cockpit/places.js';

// "Units here" raises an army: a number of men, the mix they are made of and
// the place where they gather. Rust names the men of each kind, the price and
// the food; the server trains them at the producers nearest to the place, goes
// on until the order is complete and reports every open order. Kinds that no
// owned building can train, or that an upgrade replaced, are not listed.
export const reasons = ['', '', 'Feudal Age', '', 'Already queued', 'Food', 'Wood', 'Gold', 'Stone', 'Queue full', 'Under construction', 'Needs building', '', 'Castle Age', 'Unique', 'Imperial Age'];
// What an order waits for by itself is no reason to refuse it.
const trainable = new Set([1, 5, 6, 7, 8, 9]);
const waits = ['', 'waits for food', 'waits for wood', 'waits for gold', 'waits for stone', 'waits for houses', 'no building can train the rest now'];
const resources = ['food', 'wood', 'gold', 'stone'];
const KEEP = 'aoeworld.army';
const MOST = 1_000_000;
const HINT = 'Choose the units and their number, set the place, then raise the army.';
const number = value => Math.round(value).toLocaleString('en-US');

function kept() {
  try {
    const { men, mix } = JSON.parse(localStorage.getItem(KEEP));
    const rows = mix.filter(([kind, part]) => trainingKinds[kind] && Number.isInteger(part) && part > 0);
    if (Number.isInteger(men) && men > 0) return { men, mix: rows.map(([kind, part]) => [kind, part]) };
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
    </div><div class="far-grid" role="group" aria-label="Unit type"></div>`;
  const part = selector => form.querySelector(selector);
  const count = part('input'), status = part('#units-here-status'), roster = part('.far-grid');
  const setPlace = part('#units-here-destination'), raise = part('#army-raise'), again = part('#army-again');
  const mixList = part('#army-mix'), orderList = part('#army-orders'), cost = part('[data-cost]'), food = part('[data-food]');
  let { men, mix } = kept();
  let codes = [], rust = null, place = null, open = [];
  let armed = false, visible = false, available = false, waiting = -1;
  // While an army is raised the form is one button: the orders and the units
  // need the room on a small screen. A new order folds it, a click opens it.
  let folded = false;
  count.value = String(men);
  const keep = () => {
    try { localStorage.setItem(KEEP, JSON.stringify({ men, mix })); } catch { /* It stays for this visit. */ }
  };
  const render = commandButtons();
  const options = trainingKinds.map((kind, id) => ({
    id: 'units-here-unit-' + id, label: names[kind], icon: ['entity', kind], className: 'far-cell',
  }));
  // Code 0: nothing can train it now (an upgrade replaced it); 11: no owned
  // building can. Both stay out of the list.
  const listed = id => codes.length === 0 || (codes[id] !== 0 && codes[id] !== 11);
  const ready = id => codes.length === 0 || trainable.has(codes[id]);
  const cells = options.map((option, id) => {
    const cell = render({ ...option, name: option.label });
    cell.dataset.id = String(id);
    cell.addEventListener('click', () => {
      const at = mix.findIndex(([kind]) => kind === id);
      if (at < 0) mix.push([id, 1]); else if (!folded) mix.splice(at, 1);
      keep(); fold(false);
    });
    return cell;
  });
  const presets = [20, 100, 500, 2000].map(n => {
    const chip = Object.assign(document.createElement('button'), { type: 'button', className: 'far-chip', textContent: number(n) });
    chip.addEventListener('click', () => { men = n; count.value = String(n); keep(); draw(); });
    return [n, chip];
  });
  part('.far-counts').append(...presets.map(([, chip]) => chip));

  // The men of each kind, the price and the food, as Rust counts them. It also
  // names what an upgrade made of a kind that was chosen earlier.
  function quote() {
    const values = rust?.quote(men, Uint32Array.from(mix.flat())) ?? [];
    if (values.length < 6 + 2 * mix.length) return null;
    const rows = mix.map(([, parts], at) => ({ kind: values[6 + 2 * at], men: values[7 + 2 * at], parts }));
    if (rows.some(({ kind }, at) => kind !== mix[at][0])) {
      const merged = new Map();
      for (const { kind, parts } of rows) merged.set(kind, (merged.get(kind) ?? 0) + parts);
      mix = [...merged]; keep();
      return quote();
    }
    return { cost: values.slice(0, 4), eats: values[4], lasts: values[5], rows };
  }
  function fold(value) { folded = value; draw(); }
  again.addEventListener('click', () => { fold(false); queueMicrotask(() => count.select()); });
  let mixKey = '';
  function drawMix(rows) {
    const key = JSON.stringify([rows, codes]);
    if (key === mixKey) return;
    mixKey = key;
    const held = mixList.contains(document.activeElement) ? document.activeElement.dataset.step : null;
    mixList.innerHTML = rows.map(({ kind, men: own, parts }, at) => {
      const name = names[trainingKinds[kind]], note = ready(kind) ? '' : reasons[codes[kind]] || 'Not available';
      return `<li data-kind="${trainingKinds[kind]}">${entityIcon(trainingKinds[kind])}<span><b>${own === null ? '' : `${number(own)} `}${name}</b>${note ? `<small>${note}</small>` : ''}</span>
        <button type="button" class="far-chip" data-step="${at},-1" aria-label="Fewer ${name}">−</button><i title="Its part of the army">${parts}</i><button type="button" class="far-chip" data-step="${at},1" aria-label="More ${name}">+</button></li>`;
    }).join('');
    if (held) mixList.querySelector(`[data-step="${held}"]`)?.focus();
  }
  mixList.addEventListener('click', event => {
    const step = event.target.closest('[data-step]')?.dataset.step.split(',').map(Number);
    if (!step) return;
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
    const chosen = new Set(mix.map(([kind]) => kind));
    options.forEach((option, id) => {
      const note = ready(id) ? '' : reasons[codes[id]] ?? '';
      render({ ...option, name: option.label, disabled: !available || (!ready(id) && !chosen.has(id)), note, reason: note, pressed: !folded && chosen.has(id) });
    });
    const shown = cells.filter((_, id) => listed(id));
    if (shown.length !== roster.children.length || shown.some((cell, at) => roster.children[at] !== cell)) roster.replaceChildren(...shown);
    for (const [n, chip] of presets) chip.setAttribute('aria-pressed', String(n === men));
    paintBill();
  }
  // The stock changes all the time, the units on offer hardly ever.
  function paintBill() {
    set(again, 'hidden', !folded);
    again.parentElement.toggleAttribute('data-folded', folded);
    if (folded) return;
    const bill = men > 0 && mix.length ? quote() : null;
    // Without a number the chosen units stay, only their figures are gone.
    drawMix(bill?.rows ?? mix.map(([kind, parts]) => ({ kind, men: null, parts })));
    const price = !bill ? '–' : resources.map((name, at) => bill.cost[at] ? `<span title="${name}">${icon('resources', name, name)}${number(bill.cost[at])}</span>` : '').join('');
    if (cost.dataset.price !== price) { cost.dataset.price = price; cost.innerHTML = price; }
    set(food, 'textContent', !bill ? '–' : `${number(bill.eats)} a minute · ${bill.lasts < 0 ? 'nobody eats' : bill.lasts === 0 ? 'the stock does not last for all of them' : `food lasts ${minutes(bill.lasts)}`}`);
    set(setPlace, 'textContent', armed ? 'Click the ground…' : place ? 'Change the place' : 'Set the place');
    set(setPlace, 'disabled', !available);
    setPlace.setAttribute('aria-pressed', String(armed));
    set(raise, 'disabled', !available || !place || !bill || waiting >= 0 || mix.some(([kind]) => !ready(kind)));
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
    waiting = rust?.raise(place[0], place[1], men, Uint32Array.from(mix.flat())) ?? -1;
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
    order.generals ? `under ${order.generals === 1 ? 'a General' : `${order.generals} Generals`}` : ''].filter(Boolean).join(' · ');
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
      set(node.querySelector('[data-kinds]'), 'textContent', order.lines.map(line => `${names[trainingKinds[line.kind]] ?? 'Units'} ${number(line.trained)}/${number(line.wanted)}`).join(' · '));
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
  artReady.then(() => { mixKey = ''; draw(); });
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
    units(values) {
      if (codes.length === values.length && codes.every((code, id) => code === values[id])) return;
      codes = Array.from(values);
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
      open = rows.map(([id, x, y, wait, generals, ...rest]) => {
        const lines = [];
        for (let at = 0; at + 3 < rest.length; at += 4) lines.push({ kind: rest[at], wanted: rest[at + 1], trained: rest[at + 2], queued: rest[at + 3] });
        return { id, x, y, waits: wait, generals, lines, ended: before.find(old => old.id === id)?.ended };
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
