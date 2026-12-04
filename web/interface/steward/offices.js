import { byId } from '/interface/menu/render.js';

const goals = [
  ['Settle', 'Found a Town Center'],
  ['Annex', 'Claim the province seat'],
  ['Develop', 'Develop a frontier town'],
  ['Monastery', 'Build a Monastery'],
  ['Heal', 'Send monks to heal'],
  ['Convert', 'Convert enemy units'],
  ['Relics', 'Collect relics'],
  ['Scout', 'Scout a province'],
  ['Watch', 'Watch a border'],
  ['Watchtower', 'Build an Outpost'],
  ['Balance', 'Balance healing, conversion and relics'],
];
const display = {
  RangerCaptain: 'Ranger captain',
  TownCenter: 'Town Center',
  HolderLost: 'Holder lost',
  IntentImpossible: 'Intent needs attention',
};
const labels = Object.fromEntries(goals);
const ranks = [
  ['Viceroy', 'Margrave', 'Pioneer'],
  ['Archbishop', 'Bishop', 'Abbot'],
  ['Spymaster', 'RangerCaptain', 'Outrider'],
];

function row(label, value) {
  const name = Object.assign(document.createElement('dt'), { textContent: label });
  const field = Object.assign(document.createElement('dd'), { textContent: value });
  return [name, field];
}

function card(office, hz) {
  const panel = document.createElement('article');
  const title = document.createElement('h3');
  title.textContent = display[office.rank] ?? office.rank;
  const details = document.createElement('dl');
  const { territory, intent, report, alert } = office;
  const site = `${territory.seat.x}, ${territory.seat.y}`;
  const place = office.receiver === 'Realm' ? `Realm · ${site}`
    : territory.province == null ? site : `Province ${territory.province} · ${site}`;
  const goal = intent?.goal.Civic;
  const survey = report?.notice?.Intelligence?.report;
  let latest = 'Awaiting first report';
  if (report) {
    latest = `${Math.floor(report.tick / hz)}s · ${report.strength} assigned · ${report.working} working`;
    if (goal === 'Relics') latest += ` · ${report.progress} relics stored`;
    else if (report.progress) latest += ` · ${Math.min(100, Math.floor(report.progress / 10))}% complete`;
    if (report.needs) latest += ' · Needs staff or construction';
    if (alert) latest += ` · ${display[alert] ?? alert}`;
  }
  details.append(
    ...row('Holder', office.holder == null ? 'Vacant' : `${display[office.holder_kind] ?? office.holder_kind ?? 'Entity'} #${office.holder}`),
    ...row('Territory', place),
    ...row('Intent', intent ? `${labels[goal]} · ${intent.at.x}, ${intent.at.y}` : 'None'),
    ...row('Last report', latest),
  );
  if (office.chaplain_for != null) {
    details.append(...row('Chaplain duty', `Heal General #${office.chaplain_for}`));
  }
  if (survey?.discoveries.length) {
    details.append(...row('Survey', `${survey.discoveries.length} sites observed`));
  }
  if (report?.threat) {
    const { at, seen } = report.threat;
    details.append(...row('Enemy sighting', `${at.x}, ${at.y} · seen at ${Math.floor(seen / hz)}s`));
  }
  panel.append(title, details);
  return panel;
}

export function initCivicOffices() {
  const open = Object.assign(document.createElement('button'), {
    id: 'civic-offices-open', textContent: 'Offices', type: 'button', hidden: true,
  });
  open.setAttribute('aria-haspopup', 'dialog');
  byId('selection-load').after(open);
  const dialog = Object.assign(document.createElement('dialog'), { id: 'civic-offices' });
  dialog.setAttribute('aria-labelledby', 'civic-offices-title');
  dialog.innerHTML = `
    <header><h2 id="civic-offices-title">Offices</h2><button id="civic-offices-close" type="button">Close</button></header>
    <form id="civic-offices-order">
      <label>Office <select id="civic-receiver"></select></label>
      <label>Order <select id="civic-goal"></select></label>
      <label>Tile X <input id="civic-x" type="number" min="0" step="1" required></label>
      <label>Tile Y <input id="civic-y" type="number" min="0" step="1" required></label>
      <button id="civic-camera" type="button">Use map centre</button>
      <button type="submit">Give order</button>
    </form>
    <p id="civic-office-status" role="status"></p><div id="civic-office-cards"></div>`;
  document.body.append(dialog);

  const select = byId('civic-goal'), receiver = byId('civic-receiver');
  const x = byId('civic-x'), y = byId('civic-y'), status = byId('civic-office-status');
  const cards = byId('civic-office-cards');
  const realm = { label: 'Realm office', address: [0, 0, 0], rank: null };
  let current = null, hz = 20, timer, request, rendered, command;
  let addresses = new Map();
  const refreshOrders = () => {
    const rank = addresses.get(receiver.value)?.rank;
    const orders = [
      [0, 1, 2],
      rank === 'Abbot' ? [3, 4, 5, 6] : [3, 4, 5, 6, 10],
      rank === 'Outrider' ? [7, 8] : [7, 8, 9],
    ][ranks.findIndex(track => track.includes(rank))] ?? goals.map((_, index) => index);
    const previous = select.value;
    select.replaceChildren(...orders.map(index => new Option(goals[index][1], String(index))));
    if ([...select.options].some(option => option.value === previous)) select.value = previous;
  };
  const refreshReceivers = offices => {
    const previous = receiver.value;
    addresses = new Map([['realm', realm]]);
    for (const { rank, receiver } of offices) {
      const site = receiver?.Local ?? receiver?.Region;
      if (!site) continue;
      const label = `${display[rank] ?? rank} · ${site.x}, ${site.y}`;
      addresses.set(label, { label, rank, address: [receiver.Local ? 2 : 1, site.x, site.y] });
    }
    receiver.replaceChildren(...[...addresses].map(([key, { label }]) => new Option(label, key)));
    if (addresses.has(previous)) receiver.value = previous;
    refreshOrders();
  };
  receiver.addEventListener('change', refreshOrders);
  refreshReceivers([]);

  const refresh = async () => {
    if (!dialog.open || current == null || request) return;
    const id = current;
    const token = localStorage.getItem('aoeworld.resume-token');
    if (!token) return;
    const pending = new AbortController();
    request = pending;
    try {
      const response = await fetch('/match/offices/' + id, {
        headers: { 'X-AoeWorld-Controller-Token': token },
        cache: 'no-store', signal: pending.signal,
      });
      if (!response.ok || current !== id || !dialog.open) return;
      const data = await response.json();
      const next = JSON.stringify(data);
      if (next !== rendered && current === id && dialog.open) {
        cards.replaceChildren(...data.map(office => card(office, hz)));
        refreshReceivers(data);
        status.textContent = data.length ? '' : 'Give an order to commission an office at this seat.';
        rendered = next;
      }
    } catch (error) {
      if (error.name !== 'AbortError' && current === id && dialog.open) {
        status.textContent = 'Reports temporarily unavailable';
      }
    } finally {
      if (request === pending) request = undefined;
    }
  };

  open.addEventListener('click', () => {
    dialog.showModal();
    refresh();
    timer = setInterval(refresh, 1000);
  });
  byId('civic-offices-close').addEventListener('click', () => dialog.close());
  dialog.addEventListener('close', () => {
    clearInterval(timer);
    request?.abort();
  });
  byId('civic-camera').addEventListener('click', () => {
    const map = byId('minimap').dataset;
    x.value = Math.max(0, Math.floor(Number(map.cameraX)));
    y.value = Math.max(0, Math.floor(Number(map.cameraY)));
  });
  byId('civic-offices-order').addEventListener('submit', event => {
    event.preventDefault();
    if (current == null) return;
    command?.(Number(select.value), x.valueAsNumber, y.valueAsNumber, ...addresses.get(receiver.value).address);
  });
  window.aoeCivic = {
    bind(callback) { command = callback; },
    select(id, tileX, tileY, tickHz) {
      hz = tickHz || 20;
      const next = id ?? null;
      if (current === next) return;
      current = next;
      open.hidden = next == null;
      if (dialog.open) dialog.close();
      request?.abort();
      request = rendered = undefined;
      x.value = tileX;
      y.value = tileY;
      cards.replaceChildren();
      refreshReceivers([]);
      status.textContent = '';
    },
  };
}
