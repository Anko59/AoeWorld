import { set } from '/interface/dom/update.js';
import { watching } from '/interface/spectate/request.js';
import { names } from '/interface/menu/catalog.js';

const HUD_MS = 1000;
const MAX_FALLEN = 65_536; // Same bound as a subscribed selection.
const format = new Intl.NumberFormat();
const value = n => format.format(n);
const record = row => [
  `${value(row.kills)} kills`,
  `${value(row.razes)} razes`,
  ...(row.conversions || row.kind === 'Monk' ? [`${value(row.conversions)} conversions`] : []),
].join(' · ');
const side = (row, lowerBound = false) => {
  const hp = row.max_hp ? `${Math.round(100 * row.hp / row.max_hp)}% HP` : 'HP unavailable';
  return `${lowerBound ? '≥' : ''}${value(row.committed)} value · ${hp} · ${value(row.lost)} lost`;
};

function battle(id, data) {
  const panel = document.getElementById(id);
  if (!panel) return;
  set(panel, 'hidden', !data);
  if (!data) return;
  if (!panel.firstChild) {
    panel.innerHTML = '<div><b>Your side</b> <span></span></div><div><b>Visible enemy</b> <span></span></div>';
    panel.title = 'Unweighted replacement cost in resources. Enemy value counts visible units at standard prices and losses observed during the fight.';
  }
  const [own, enemy] = panel.querySelectorAll('span');
  set(own, 'textContent', side(data.own));
  set(enemy, 'textContent', side(data.enemy, true));
}

let selection = [], selectedActors = [], alertPlace, timer, active, world, cursor;
let selectionKey = '', selectionHandle, previousToken;
const fallen = new Map();

const totalListeners = new Set();
// Kill and raze totals of the selected owned actors, once per poll (the selection shell's record).
export function onRecordTotals(listener) {
  totalListeners.add(listener);
  return () => totalListeners.delete(listener);
}

function draw(data) {
  const rows = data?.records ?? [];
  const totals = { kills: 0, razes: 0, dealt: 0, taken: 0, alive: 0,
    victims: rows.length === 1 ? rows[0].kills_by : null,
    lost: data?.selected_battle?.own.lost, byKind: new Map() };
  for (const row of rows) {
    // The army stacks read the same rows per unit kind.
    let kind = totals.byKind.get(row.kind);
    if (!kind) totals.byKind.set(row.kind, kind = { kills: 0, razes: 0, dealt: 0, taken: 0 });
    kind.kills += row.kills || 0;
    kind.razes += row.razes || 0;
    kind.dealt += (row.dealt_quarters ?? 0) / 4;
    kind.taken += (row.taken_quarters ?? 0) / 4;
    totals.kills += row.kills || 0;
    totals.razes += row.razes || 0;
    totals.dealt += (row.dealt_quarters ?? 0) / 4;
    totals.taken += (row.taken_quarters ?? 0) / 4;
    totals.alive += row.alive_ticks ?? 0;
  }
  for (const listener of totalListeners) listener(data && selection.length ? totals : null);
  writeRecords('unit-record', rows.map(row =>
    rows.length === 1 ? record(row) : `${names[row.kind] ?? row.kind} · ${record(row)}`));
  const deaths = data?.deaths ?? [];
  writeRecords('fallen-record', deaths.flatMap(([id, row]) => {
    const kind = fallen.get(id);
    return kind ? [`${names[kind] ?? kind} lost · ${record(row)}`] : [];
  }));
  const captain = selectedActors.length === 1 && selectedActors[0].kind === 'Captain';
  battle('selection-battle', captain ? null : data?.selected_battle);
  battle('captain-battle', captain ? data?.selected_battle : null);
  battle('alert-battle', data?.alert_battle);
}

function writeRecords(id, parts) {
  const panel = document.getElementById(id);
  if (!panel) return;
  set(panel, 'textContent', parts.join('\n'));
  set(panel, 'hidden', !parts.length);
  set(panel, 'tabIndex', parts.length > 3 ? 0 : -1);
}

function hasInterest() {
  return selection.length || alertPlace || fallen.size;
}

function retainFallen(data) {
  // A drop can be a click, loss of visibility, or a death. Only the
  // authoritative reply keeps a candidate after its first request.
  const confirmed = new Set(data.pending_deaths ?? []);
  for (const [id] of data.deaths) confirmed.add(id);
  for (const id of fallen.keys()) {
    if (!confirmed.has(id)) fallen.delete(id);
  }
}

async function refresh() {
  // A watcher has no seat: a token this browser holds is the player's, not theirs.
  if (active || !hasInterest() || document.hidden || watching()) return;
  const token = localStorage.getItem('aoeworld.resume-token');
  if (!token) return;
  if (token !== previousToken) {
    previousToken = token;
    fallen.clear();
    world = cursor = selectionHandle = undefined;
    draw(null);
  }
  const request = { stale: false };
  active = request;
  try {
    const headers = { 'Content-Type': 'application/json', 'X-AoeWorld-Controller-Token': token };
    if (cursor) headers['X-AoeWorld-Stats-Cursor'] = cursor;
    const response = await fetch('/match/combat-statistics', {
      method: 'POST', headers, signal: AbortSignal.timeout(6000),
      body: JSON.stringify({
        selected: selectionHandle ? undefined : selection,
        selection: selectionHandle, fallen: fallen.size ? [...fallen.keys()] : undefined,
        alert: alertPlace, world,
      }),
    });
    const data = response.status === 200 ? await response.json() : null;
    if (request.stale || token !== localStorage.getItem('aoeworld.resume-token')) return;
    if (response.status === 409 || response.status === 401) {
      combatStatistics.reset();
      return;
    }
    if (response.status === 410) { selectionHandle = undefined; return; }
    if (response.status === 404) { selectionHandle = undefined; draw(null); return; }
    if (!response.ok) return;
    selectionHandle = response.headers.get('x-aoeworld-selection') ?? undefined;
    if (response.status === 204) return;
    world = data.world;
    cursor = response.headers.get('etag');
    retainFallen(data);
    draw(data);
    if (alertPlace && !data.alert_battle) alertPlace = undefined;
  } catch (error) {
    if (!request.stale) {
      draw(null);
      cursor = undefined;
    }
  } finally {
    active = undefined;
    if (request.stale) void refresh();
    else schedule();
  }
}

function schedule() {
  clearTimeout(timer);
  if (hasInterest()) timer = setTimeout(refresh, HUD_MS);
}

function restart() {
  clearTimeout(timer);
  cursor = undefined;
  draw(null);
  // Keep one read in flight. A selection change can arrive after HTTP 200
  // but before the body, when aborting would turn success into a failed POST.
  if (active) active.stale = true;
  else void refresh();
}

export const combatStatistics = {
  select(actors) {
    // Own actors and visible enemy units or buildings (player >= 0); the server
    // refuses an enemy the viewer cannot see right now.
    const owned = actors.filter(actor => actor.owned || actor.player >= 0);
    const ids = owned.map(actor => actor.id);
    const key = ids.join(',');
    const previous = selectedActors;
    selectedActors = owned;
    if (key === selectionKey) return;
    const current = new Set(ids);
    for (const id of current) fallen.delete(id);
    for (const actor of previous) {
      if (current.has(actor.id)) continue;
      if (fallen.size === MAX_FALLEN) fallen.delete(fallen.keys().next().value);
      fallen.set(actor.id, actor.kind);
    }
    selectionKey = key;
    selectionHandle = undefined;
    selection = ids;
    restart();
  },
  alert(x, y) {
    const place = [Math.floor(x), Math.floor(y)];
    if (alertPlace?.every((value, index) => value === place[index])) return;
    alertPlace = place;
    restart();
  },
  reset() {
    selection = []; selectedActors = []; selectionKey = '';
    fallen.clear();
    alertPlace = world = selectionHandle = undefined;
    restart();
  },
};

document.addEventListener('visibilitychange', () => {
  if (!document.hidden) void refresh();
});
