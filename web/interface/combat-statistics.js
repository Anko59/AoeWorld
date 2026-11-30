import { set } from '/interface/dom/update.js';
import { names } from '/interface/menu/catalog.js';

const HUD_MS = 1000;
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

function draw(data) {
  const panel = document.getElementById('unit-record');
  const rows = data?.records ?? [], deaths = data?.deaths ?? [];
  if (panel) {
    const parts = rows.map(row => {
      const kind = names[row.kind] ?? row.kind;
      return rows.length === 1 ? record(row) : `${kind} · ${record(row)}`;
    });
    for (const [id, row] of deaths) {
      const actor = selectedActors.find(actor => actor.id === id);
      if (actor) parts.push(`${names[actor.kind] ?? actor.kind} lost · ${record(row)}`);
    }
    set(panel, 'textContent', parts.join('\n'));
    set(panel, 'hidden', !parts.length);
    set(panel, 'tabIndex', parts.length > 3 ? 0 : -1);
  }
  const general = selectedActors.length === 1 && selectedActors[0].kind === 'General';
  battle('selection-battle', general ? null : data?.selected_battle);
  battle('general-battle', general ? data?.selected_battle : null);
  battle('alert-battle', data?.alert_battle);
}

async function refresh() {
  if (active || (!selection.length && !alertPlace) || document.hidden) return;
  const token = localStorage.getItem('aoeworld.resume-token');
  if (!token) return;
  if (token !== previousToken) {
    previousToken = token;
    world = cursor = selectionHandle = undefined;
    draw(null);
  }
  const request = new AbortController();
  active = request;
  try {
    const headers = { 'Content-Type': 'application/json', 'X-AoeWorld-Controller-Token': token };
    if (cursor) headers['X-AoeWorld-Stats-Cursor'] = cursor;
    const response = await fetch('/match/combat-statistics', {
      method: 'POST', headers, signal: request.signal,
      body: JSON.stringify({
        selected: selectionHandle ? undefined : selection,
        selection: selectionHandle, alert: alertPlace, world,
      }),
    });
    if (active !== request || token !== localStorage.getItem('aoeworld.resume-token')) return;
    if (response.status === 409 || response.status === 401) {
      combatStatistics.reset();
      return;
    }
    if (response.status === 410) { selectionHandle = undefined; return; }
    if (!response.ok) return;
    selectionHandle = response.headers.get('x-aoeworld-selection') ?? undefined;
    if (response.status === 204) return;
    const data = await response.json();
    if (active !== request || token !== localStorage.getItem('aoeworld.resume-token')) return;
    world = data.world;
    cursor = response.headers.get('etag');
    draw(data);
    if (alertPlace && !data.alert_battle) alertPlace = undefined;
  } catch (error) {
    if (active === request && !request.signal.aborted) {
      draw(null);
      cursor = undefined;
    }
  } finally {
    if (active === request) {
      active = undefined;
      schedule();
    }
  }
}

function schedule() {
  clearTimeout(timer);
  if (selection.length || alertPlace) timer = setTimeout(refresh, HUD_MS);
}

function restart() {
  clearTimeout(timer);
  active?.abort();
  active = cursor = undefined;
  draw(null);
  void refresh();
  schedule();
}

export const combatStatistics = {
  select(actors) {
    const owned = actors.filter(actor => actor.owned);
    const key = owned.map(actor => actor.id).join(',');
    selectedActors = owned;
    if (key === selectionKey) return;
    selectionKey = key;
    selectionHandle = undefined;
    selection = owned.map(actor => actor.id);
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
    alertPlace = world = selectionHandle = undefined;
    restart();
  },
};

document.addEventListener('visibilitychange', () => {
  if (!document.hidden) void refresh();
});
