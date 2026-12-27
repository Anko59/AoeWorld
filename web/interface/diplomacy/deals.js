// Peace and other deals: what you give, what you want and for how long.
import { provinceAt, provinceWords } from '/navigation/landscape/provinces/names.js';
import { initPicking } from './land.js';

const resources = ['Food', 'Wood', 'Gold', 'Stone'];
const element = (tag, text, attributes = {}) => {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  return node;
};
const button = (text, act) => {
  const node = element('button', text, { type: 'button' });
  node.addEventListener('click', act);
  return node;
};
const emptyClauses = () => ({ domains: [], provinces: [], resources: [0, 0, 0, 0] });
const provinceName = (seat, mapSide) => {
  const id = provinceAt(seat.tile.x, seat.tile.y, mapSide);
  return id ? provinceWords(`Province ${id}`, seat.tile, mapSide) : '';
};

// A town as a person would say it: where, how far and who lives there. The
// coordinates are added only when two towns would otherwise read the same.
function townName(seat, list, mapSide) {
  const words = town => [
    provinceName(town, mapSide) ? `Town in ${provinceName(town, mapSide)}` : 'Town',
    town.fromCapital === null ? '' : `${town.fromCapital} tiles from your capital`,
    town.people === null ? '' : `${town.people} ${town.people === 1 ? 'person' : 'people'}`,
  ].filter(Boolean).join(', ');
  const own = words(seat);
  return list.some(other => other.id !== seat.id && words(other) === own)
    ? `${own} (at ${seat.tile.x}, ${seat.tile.y})` : own;
}

function clock(seconds) {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

// One column of the form: what a side hands over.
function side(title, label) {
  const root = element('fieldset');
  root.append(element('legend', title));
  const amounts = resources.map(name => {
    const line = element('label', name);
    const input = element('input', undefined, {
      type: 'number', min: 0, max: 1000000, step: 50, value: 0, 'aria-label': `${label} ${name.toLowerCase()}`,
    });
    line.append(input);
    root.append(line);
    return input;
  });
  const search = element('input', undefined, { type: 'search', placeholder: 'Search towns', 'aria-label': `${label} search` });
  const lands = element('div', undefined, { class: 'deal-lands', role: 'group', 'aria-label': `${label} land` });
  root.append(search, lands);
  const picked = { domain: new Set(), province: new Set() };
  let seats, mapSide = 0;
  // A town whose province is picked goes with it, and is not named twice.
  const covered = seat => seat.governor != null && picked.province.has(seat.governor);
  const provinces = () => new Map((seats ?? []).filter(seat => seat.governor != null)
    .map(seat => [seat.governor, seat]));
  const filter = () => {
    const wanted = search.value.trim().toLowerCase();
    for (const line of lands.querySelectorAll('label')) line.hidden = !line.textContent.toLowerCase().includes(wanted);
  };
  search.addEventListener('input', filter);
  search.addEventListener('keydown', event => { if (event.key === 'Enter') event.preventDefault(); });
  const check = (kind, id, text, inside) => {
    const line = element('label');
    const box = element('input', undefined, { type: 'checkbox', value: id });
    box.checked = inside || picked[kind].has(id);
    box.disabled = Boolean(inside);
    box.addEventListener('change', () => {
      if (box.checked) picked[kind].add(id);
      else picked[kind].delete(id);
      render();
    });
    line.append(box, inside ? `${text} (in the province)` : text);
    lands.append(line);
  };
  const render = () => {
    search.hidden = !(seats?.length > 8);
    lands.replaceChildren();
    if (!seats) return lands.append(element('small', 'Asking for the list of towns…'));
    for (const [governor, seat] of provinces()) check('province', governor, `All of ${provinceName(seat, mapSide)}`);
    for (const seat of seats) check('domain', seat.id, townName(seat, seats, mapSide), covered(seat));
    if (!seats.length) lands.append(element('small', 'No town to hand over.'));
    filter();
  };
  const flip = (set, ids) => {
    const remove = ids.every(id => set.has(id));
    for (const id of ids) {
      if (remove) set.delete(id);
      else set.add(id);
    }
  };
  return {
    root,
    get seats() { return seats; },
    // Every listed town that would change hands.
    towns: () => (seats ?? []).filter(seat => covered(seat) || picked.domain.has(seat.id)),
    clauses: () => ({
      domains: (seats ?? []).filter(seat => !covered(seat) && picked.domain.has(seat.id)).map(seat => seat.id),
      provinces: [...provinces().keys()].filter(id => picked.province.has(id)),
      resources: amounts.map(input => Math.max(0, Math.floor(input.valueAsNumber || 0))),
    }),
    // A click on the map: a town, a whole province or the towns in one.
    toggle({ seat, province, towns }) {
      if (province != null) flip(picked.province, [province]);
      else if (towns) flip(picked.domain, towns.map(town => town.id));
      else if (covered(seat)) {
        // Taking one town out leaves the rest of its province picked.
        picked.province.delete(seat.governor);
        for (const other of seats) if (other.governor === seat.governor && other !== seat) picked.domain.add(other.id);
        picked.domain.delete(seat.id);
      } else flip(picked.domain, [seat.id]);
      render();
    },
    // What is picked stays while the list of seats is refreshed.
    list(next, side = mapSide) {
      seats = next;
      mapSide = side;
      render();
    },
    set(clauses) {
      amounts.forEach((input, i) => { input.value = clauses.resources[i]; });
      picked.domain = new Set(clauses.domains);
      picked.province = new Set(clauses.provinces);
      render();
    },
  };
}

export function initDeals(panel, send) {
  let viewer, players = new Map(), offers = [], last = '', mapSide = 0, settled = '';
  const seats = new Map();

  const root = element('section', undefined, { id: 'diplomacy-deals', 'aria-label': 'Make peace' });
  const open = element('ul', undefined, { id: 'deal-offers' });
  const form = element('form', undefined, { id: 'deal-form' });
  const partner = element('select', undefined, { 'aria-label': 'Make peace with' });
  const give = side('I give', 'Give');
  const want = side('I want', 'Want');
  const truce = element('select', undefined, { 'aria-label': 'Length of the truce' });
  for (const [minutes, text] of [[0, 'No truce'], [5, '5 minutes'], [10, '10 minutes'], [20, '20 minutes'], [30, '30 minutes']]) {
    truce.append(new Option(text, minutes * 60));
  }
  truce.value = 600;
  const stance = element('select', undefined, { 'aria-label': 'Stance after the deal' });
  for (const [value, text] of [['', 'Stance unchanged'], ['Ally', 'Become allies'], ['Neutral', 'Become neutral']]) {
    stance.append(new Option(text, value));
  }
  const withLabel = element('label', 'With');
  withLabel.append(partner);
  const truceLabel = element('label', 'Truce');
  truceLabel.append(truce);
  const sides = element('div', undefined, { class: 'deal-sides' });
  sides.append(give.root, want.root);
  const picking = initPicking(panel, give, want);
  form.append(withLabel, sides, button('Pick on the map', () => picking.start()), truceLabel, stance,
    element('button', 'Offer', { type: 'submit' }));
  root.append(element('h3', 'Make peace'), open, form);
  panel.querySelector('header').after(root);

  const listSides = () => {
    give.list(seats.get(viewer), mapSide);
    want.list(seats.get(Number(partner.value)), mapSide);
  };
  // One list of towns comes per server step: the other realm's is asked after yours.
  let next = null;
  const ask = () => {
    if (partner.value === '') return;
    next = Number(partner.value);
    send(viewer, 'Seats');
  };
  partner.addEventListener('change', () => {
    want.set(emptyClauses());
    listSides();
    ask();
  });
  form.addEventListener('submit', event => {
    event.preventDefault();
    if (partner.value === '' || !form.reportValidity()) return;
    send(Number(partner.value), {
      Offer: {
        give: give.clauses(),
        want: want.clauses(),
        truce_seconds: Number(truce.value),
        stance: stance.value || null,
      },
    });
  });

  const describe = (clauses, owner, unnamed) => {
    const parts = clauses.resources.flatMap((amount, i) => amount ? [`${amount} ${resources[i].toLowerCase()}`] : []);
    const known = seats.get(owner) ?? [];
    for (const id of clauses.domains) {
      const seat = known.find(other => other.id === id);
      parts.push(seat ? `the ${townName(seat, known, mapSide).replace(/^Town/, 'town')}` : 'a town');
    }
    for (const id of clauses.provinces) {
      const seat = known.find(other => other.governor === id);
      const name = seat && provinceName(seat, mapSide);
      if (!name) unnamed();
      parts.push(name ? `all of ${name}` : 'an unidentified province');
    }
    return parts.join(', ') || 'nothing';
  };

  // The other side's offer, turned round, ready to be changed and sent back.
  const counter = offer => {
    partner.value = offer.from;
    listSides();
    give.set(offer.terms.want);
    want.set(offer.terms.give);
    truce.value = offer.terms.truce_seconds;
    stance.value = offer.terms.stance ?? '';
    ask();
    form.scrollIntoView({ block: 'nearest' });
  };

  const offerRow = offer => {
    const mine = offer.from === viewer;
    const other = players.get(mine ? offer.to : offer.from)?.name ?? 'Unknown realm';
    let missing = false;
    const unnamed = () => { missing = true; };
    const gives = describe(offer.terms.give, offer.from, unnamed);
    const wants = describe(offer.terms.want, offer.to, unnamed);
    const length = offer.terms.truce_seconds ? `, truce ${clock(offer.terms.truce_seconds)}` : '';
    const pact = offer.terms.stance === 'Ally' ? ', alliance' : offer.terms.stance === 'Neutral' ? ', neutrality' : '';
    const text = mine
      ? `To ${other}: you give ${gives}, you get ${wants}${length}${pact}.`
      : `${other} offers: you get ${gives}, you give ${wants}${length}${pact}.`;
    const line = element('li', text);
    const time = element('small', ` (${clock(offer.seconds_left)} left)`);
    line.append(time);
    if (mine) {
      line.append(button('Withdraw', () => send(offer.to, { Withdraw: { offer: offer.id } })));
    } else {
      const accept = button('Accept', () => send(offer.from, { Accept: { offer: offer.id } }));
      accept.disabled = missing;
      line.append(
        accept,
        button('Refuse', () => send(offer.from, { Refuse: { offer: offer.id } })),
        button('Counter', () => counter(offer)),
      );
    }
    return { line, time };
  };
  // Rows stay while their text does, so a button is not replaced under the pointer.
  const rows = new Map();
  const listOffers = () => {
    const shown = offers.map(offer => {
      const made = offerRow(offer);
      const old = rows.get(offer.id);
      if (old && old.line.firstChild.textContent === made.line.firstChild.textContent) {
        old.time.textContent = made.time.textContent;
        return old.line;
      }
      rows.set(offer.id, made);
      return made.line;
    });
    for (const id of rows.keys()) if (!offers.some(offer => offer.id === id)) rows.delete(id);
    const same = shown.length === open.children.length && shown.every((line, i) => line === open.children[i]);
    if (!same) open.replaceChildren(...shown);
  };

  const truces = element('p', undefined, { id: 'deal-truces' });
  open.before(truces);
  // An open offer may name land we haven't listed yet. Ask the other realm once.
  const asked = new Set();
  const nameOffered = () => {
    for (const id of asked) if (!rows.has(id)) asked.delete(id);
    const unnamed = offer => {
      const land = offer.from === viewer ? offer.terms.want : offer.terms.give;
      return !asked.has(offer.id) && land.domains.length + land.provinces.length > 0;
    };
    const offer = offers.find(unnamed);
    if (!offer) return;
    asked.add(offer.id);
    send(offer.from === viewer ? offer.to : offer.from, 'Seats');
  };
  const listTruces = list => {
    truces.textContent = list.map(([player, seconds]) => `Truce with ${players.get(player)?.name ?? 'a realm'}: ${clock(seconds)}`).join(' · ');
    truces.hidden = !list.length;
  };
  listTruces([]);

  return {
    opened: ask,
    // A settled deal moves towns: ask for both lists again.
    log(entries) {
      const done = entries.filter(row => row[4] === 16 && row[6] === 2).map(row => `${row[0]}:${row[1]}`).join();
      if (done === settled) return;
      settled = done;
      if (done) ask();
    },
    pick: picking.pick,
    marks: picking.marks,
    place: picking.place,
    setPlayers(you, list, side) {
      mapSide = side;
      viewer = you;
      players = list;
      const others = [...list].filter(([id]) => id !== you);
      // Those at war with you first: peace is what a deal is mostly for.
      others.sort(([, a], [, b]) => a.stance - b.stance);
      const names = JSON.stringify(others.map(([id, player]) => [id, player.name]));
      if (names === last) return;
      last = names;
      const chosen = partner.value;
      partner.replaceChildren(...others.map(([id, player]) => new Option(player.name, id)));
      if (others.some(([id]) => String(id) === chosen)) partner.value = chosen;
      root.hidden = !others.length;
      listSides();
      listOffers();
    },
    // What the server says: open offers and, when asked, a realm's towns.
    update(view) {
      offers = view.offers ?? [];
      listTruces(view.truces ?? []);
      if (view.seats_listed) {
        const { player, seats: listed } = view.seats_listed;
        seats.set(player, listed);
        listSides();
        if (player === viewer && next !== null) {
          send(next, 'Seats');
          next = null;
        } else if (next === null) {
          nameOffered();
        }
      }
      listOffers();
    },
  };
}
