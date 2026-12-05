import { byId } from '/interface/menu/render.js';

const tracks = {
  Army: ['General', 'Lieutenant', 'Centurion', 'Sergeant'],
  Economy: ['Steward', 'Prefect'],
  Works: ['WardenOfTheMarch', 'Castellan', 'MasterBuilder'],
  Navy: ['Admiral', 'Commodore', 'Captain'],
  Church: ['Archbishop', 'Bishop', 'Abbot'],
  Intelligence: ['Spymaster', 'RangerCaptain', 'Outrider'],
  Expansion: ['Viceroy', 'Margrave', 'Pioneer'],
};

export const reportName = rank => rank.replace(/([a-z])([A-Z])/g, '$1 $2')
  .replace('Of The', 'of the');
export const officeKey = id => id ? id.rank + "/" + id.key : "";
const label = id => id ? reportName(id.rank) : 'Battle alert';
const rankTrack = new Map(Object.entries(tracks).flatMap(([track, ranks]) =>
  ranks.map(rank => [rank, track])));

export function reportDate(tick, hz) {
  const seconds = Math.floor(tick / hz);
  return [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
    .map(value => String(value).padStart(2, '0')).join(':');
}

export function reportText(entry) {
  const { news, alert, strength, working, progress } = entry;
  if (news === 'Attack') return 'Attack on your forces';
  if (news === 'SettlementAttacked') return 'Attack on your territory';
  if (news === 'ProvinceOfficeStaffed') return 'Province office staffed';
  if (news === 'ProvinceOfficeVacant') return 'Province office lost its holder';
  if (alert === 'Attacked') return 'Attack reported';
  if (alert === 'HolderLost') return 'Office holder lost';
  if (alert === 'IntentImpossible') return 'Order needs attention';
  if (news === 'EnemySighted') return 'Enemy spotted';
  if (news === 'ArmyArrived') return 'General reached the destination';
  if (news?.ArmySmaller) return `Army roster down by ${news.ArmySmaller}`;
  if (news?.FoundationPlaced) return `${reportName(news.FoundationPlaced)} foundation placed`;
  const rank = entry.office.rank;
  const track = rankTrack.get(rank);
  if (track === 'Economy') return `${working} working · ${Math.max(0, strength - working)} idle workers`;
  if (track === 'Army') return `${strength} in the army`;
  if (track === 'Navy') return `${strength} assigned · ${working} active`;
  if (rank === 'Castellan' || rank === 'WardenOfTheMarch') return `${working} builders · ${progress} jobs completed`;
  if (rank === 'MasterBuilder') return `${working} builders on site`;
  return `${strength} assigned · ${working} working`;
}

export async function officeRequest(path, token, signal) {
  const response = await fetch(path, {
    headers: { 'X-AoeWorld-Controller-Token': token },
    cache: 'no-store', signal,
  });
  if (!response.ok) throw new Error(`Office reports: ${response.status}`);
  return response.json();
}

export function initReportFeed() {
  const open = byId('office-reports-open'), playground = byId('playground');
  const dialog = Object.assign(document.createElement('dialog'), { id: 'office-reports' });
  dialog.className = 'office-dialog';
  dialog.setAttribute('aria-labelledby', 'office-reports-title');
  dialog.innerHTML = `
    <header><h2 id="office-reports-title">Office reports</h2><button type="button" data-close>Close</button></header>
    <div class="report-filters">
      <label>Track <select id="report-track"><option value="">All tracks</option></select></label>
      <label>Rank <select id="report-rank"></select></label>
      <label hidden>Office <select id="report-office"></select></label>
      <label><input id="report-alerts" type="checkbox"> Alerts only</label>
    </div>
    <p data-status role="status"></p><div class="office-cards" id="report-entries"></div>`;
  playground.append(dialog);

  const track = byId('report-track'), rank = byId('report-rank'), office = byId('report-office');
  const alerts = byId('report-alerts'), list = byId('report-entries');
  const status = dialog.querySelector('[data-status]');
  let token, pending, timer, cursor = 0, selected = null;
  let hz = 20;
  const batches = new Map();
  const cards = new Map();
  track.append(...Object.keys(tracks).map(name => new Option(name, name)));

  function ranks(value = '') {
    rank.replaceChildren(new Option('All ranks', ''), ...(tracks[track.value] ?? Object.values(tracks).flat())
      .map(name => new Option(reportName(name), name)));
    rank.value = value;
  }

  function showOffice(id) {
    selected = id;
    office.parentElement.hidden = !id;
    office.replaceChildren(new Option('All offices', ''));
    if (id) {
      office.add(new Option(label(id), officeKey(id)));
      office.value = officeKey(id);
    }
  }

  function card(entry) {
    const article = document.createElement('article');
    const heading = Object.assign(document.createElement('h3'), { textContent: label(entry.office) });
    const date = Object.assign(document.createElement('time'), { textContent: reportDate(entry.tick, hz) });
    const text = Object.assign(document.createElement('p'), { textContent: reportText(entry) });
    const { x, y } = entry.at;
    const jump = Object.assign(document.createElement('button'), { type: 'button', textContent: `Jump to ${x}, ${y}` });
    jump.dataset.location = `${x},${y}`;
    jump.addEventListener('click', () => {
      dialog.close();
      window.aoeNavigation?.jumpToTile(x, y);
    });
    if (entry.alert) article.dataset.alert = entry.alert;
    article.append(heading, date, text, jump);
    return article;
  }

  function render() {
    const rows = [...batches.values()].flat()
      .filter(entry => (!alerts.checked || entry.alert)
        && (!track.value || rankTrack.get(entry.office?.rank) === track.value)
        && (!rank.value || entry.office?.rank === rank.value)
        && (!selected || officeKey(entry.office) === officeKey(selected)))
      .sort((a, b) => b.tick - a.tick || b.sequence - a.sequence);
    const visible = new Set(rows.map(entry => entry.sequence));
    const focused = document.activeElement;
    for (const [sequence, node] of cards) {
      if (!visible.has(sequence)) {
        node.remove();
        cards.delete(sequence);
      }
    }
    let next = list.firstElementChild;
    for (const entry of rows) {
      if (!cards.has(entry.sequence)) cards.set(entry.sequence, card(entry));
      const node = cards.get(entry.sequence);
      if (node !== next) list.insertBefore(node, next);
      next = node.nextElementSibling;
    }
    if (list.contains(focused) && focused !== document.activeElement) focused.focus({ preventScroll: true });
    const message = rows.length ? '' : 'No reports match these filters.';
    if (status.textContent !== message) status.textContent = message;
  }

  function reset() {
    pending?.abort();
    pending = undefined;
    token = undefined;
    cursor = 0;
    batches.clear();
    cards.clear();
    list.replaceChildren();
  }

  async function refresh() {
    if (!dialog.open || pending) return;
    const controller = localStorage.getItem('aoeworld.resume-token');
    if (!controller) return;
    if (token !== controller) {
      reset();
      token = controller;
    }
    const request = new AbortController();
    pending = request;
    try {
      const data = await officeRequest('/match/office-reports?after=' + cursor, token, request.signal);
      if (!dialog.open || request !== pending || token !== localStorage.getItem('aoeworld.resume-token')) return;
      hz = data.hz;
      for (const entry of data.entries) {
        const key = entry.alert ? 'alerts' : entry.office.rank;
        if (!batches.has(key)) batches.set(key, []);
        const batch = batches.get(key);
        batch.push(entry);
        if (batch.length > (entry.alert ? data.alert_limit : data.rank_limit)) batch.shift();
        cursor = entry.sequence;
      }
      render();
    } catch (error) {
      if (request === pending && dialog.open) status.textContent = 'Reports temporarily unavailable. Retrying…';
    } finally {
      if (request === pending) pending = undefined;
    }
  }

  function show(id = null) {
    track.value = rankTrack.get(id?.rank) ?? '';
    ranks(id?.rank);
    showOffice(id);
    alerts.checked = false;
    if (!dialog.open) {
      dialog.show();
      open.setAttribute('aria-expanded', 'true');
      timer = setInterval(refresh, 1000);
    }
    render();
    refresh();
  }

  track.addEventListener('change', () => { ranks(); showOffice(null); render(); });
  rank.addEventListener('change', () => { showOffice(null); render(); });
  office.addEventListener('change', () => { showOffice(null); render(); });
  alerts.addEventListener('change', render);
  open.addEventListener('click', () => dialog.open ? dialog.close() : show());
  dialog.querySelector('[data-close]').addEventListener('click', () => dialog.close());
  dialog.addEventListener('keydown', event => { if (event.key === 'Escape') dialog.close(); });
  dialog.addEventListener('close', () => {
    if (dialog.open) return;
    clearInterval(timer);
    pending?.abort();
    pending = undefined;
    open.setAttribute('aria-expanded', 'false');
  });
  const ready = () => {
    open.disabled = playground.dataset.controllerReady !== 'true';
    if (open.disabled) { dialog.close(); reset(); }
  };
  new MutationObserver(ready).observe(playground,
    { attributes: true, attributeFilter: ['data-controller-ready'] });
  ready();
  return { show };
}
