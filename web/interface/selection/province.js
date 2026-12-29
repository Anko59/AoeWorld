import { entityIcon } from '/interface/ui-art.js';
import units from '../menu/units.js';
import { escapeMarkup, mountPanel } from '../menu/render.js';

// A seated Governor's province (Task #2015, mockups H08 and H09): Overview is one tile per
// Steward seat plus the Vassal seat; Details is one row per town. The numbers come from
// crates/client/src/village/steward/province.rs. Per-seat income is not tracked: the province
// total is.

const RESOURCES = ['Food', 'Wood', 'Gold', 'Stone'];
const LETTERS = ['F', 'W', 'G', 'S'];
const STEWARD_COST = units.find(row => row[1] === 'Steward')?.[11] ?? [0, 0, 0, 0];

const price = cost => cost.slice(0, 4).map((amount, i) => amount ? `${amount} ${LETTERS[i]}` : '').filter(Boolean).join(' · ');
const income = amounts => amounts.map((amount, i) => amount ? `${amount} ${LETTERS[i]}` : '').filter(Boolean).join(' · ') || 'none yet';

// One resource at a clear majority, otherwise the strongest two.
export function focusName(weights) {
  if (!weights) return '—';
  const total = weights.reduce((sum, weight) => sum + weight, 0) || 1;
  const order = weights.map((weight, i) => [weight, i]).sort((a, b) => b[0] - a[0]);
  if (order[0][0] / total >= 0.6) return RESOURCES[order[0][1]];
  return order[0][0] === order[3][0] ? 'Balanced' : `${RESOURCES[order[0][1]]} + ${RESOURCES[order[1][1]]}`;
}

// A town counts as a filled seat while its Steward sits or is being trained there.
export const filled = town => town.seated || town.training;

// Seats the province calls for (never fewer than the Stewards it already has), the towns
// that fill them, and the free towns a vacant seat can train its Steward at.
export function seatsOf(data) {
  const towns = data.towns.map((town, i) => ({ ...town, name: `Town ${i + 1}` }));
  const seated = towns.filter(filled);
  const free = towns.filter(town => !filled(town) && town.complete && town.queueFree);
  // The card names only the nearest towns. Count distant Stewards as well.
  const unlisted = Math.max(0, data.stewards - towns.filter(town => town.seated).length);
  const vacant = Array.from({ length: Math.max(0, data.capacity - seated.length - unlisted) }, (_, i) => free[i] ?? null);
  return { towns, seated, vacant, unlisted, needs: vacant.length };
}

const seatTile = town => {
  const state = town.seated ? `${town.managed} / ${town.cap} villagers` : 'training a Steward';
  return `<div class="seat" role="listitem" data-town="${town.id}">
    <span class="seat-face">${entityIcon('Steward')}</span>
    <b><button type="button" data-jump="${town.id}" title="Show ${town.name} on the map">${town.name}</button></b><span>${state}</span><small>${town.seated ? focusName(town.weights) : ' '}</small></div>`;
};

const vacantTile = town => `<div class="seat vacant" role="listitem">
  <span class="seat-face"></span><b>Vacant</b>
  <button type="button" class="plank" data-train="${town?.id ?? ''}" ${town ? '' : 'disabled'} title="${town ? `Train a Steward at ${town.name}` : 'Needs a finished Town Center of this province without a Steward'}">Train Steward</button>
  <small>${price(STEWARD_COST)}</small></div>`;

function vassalTile(vassal) {
  if (!vassal) return '<div class="seat vacant vassal" role="listitem"><span class="seat-face"></span><b>No Vassal</b><span>needs a Castle</span><small> </small></div>';
  if (!vassal.seated) {
    return `<div class="seat vacant vassal" role="listitem"><span class="seat-face"></span><b>${vassal.training ? 'Vassal training' : 'No Vassal'}</b><span>${vassal.training ? 'at the Castle' : 'train one at the Castle'}</span><small> </small></div>`;
  }
  const work = vassal.total ? `${vassal.completed} / ${vassal.total} works` : 'no works';
  return `<div class="seat vassal" role="listitem"><span class="seat-face">${entityIcon('Vassal')}</span>
    <b><button type="button" data-jump="${vassal.castle}" title="Show the Castle on the map">Vassal</button></b><span>crew ${vassal.crew ?? 0}</span><small>${work}</small></div>`;
}

const row = town => `<tr data-town="${town.id}"><th scope="row">${town.name}</th>
  <td>${town.seated ? 'Steward' : town.training ? 'training' : town.complete ? 'vacant' : 'building'}</td>
  <td>${town.seated ? `${town.managed} / ${town.cap}` : '—'}</td><td>${town.seated ? focusName(town.weights) : '—'}</td>
  <td>${town.wait ?? '—'}</td><td>(${town.x}, ${town.y})</td>
  <td><button type="button" class="plank" data-jump="${town.id}" title="Show ${town.name}">Go</button></td></tr>`;

function vassalRow(vassal) {
  const work = !vassal ? 'no Castle' : !vassal.seated ? (vassal.training ? 'training' : 'vacant')
    : `${vassal.completed} / ${vassal.total} works${vassal.next ? ` · next ${escapeMarkup(vassal.next)}` : ''}`;
  const go = vassal ? `<button type="button" class="plank" data-jump="${vassal.castle}" title="Show the Castle">Go</button>` : '';
  return `<tr class="vassal-row"><th scope="row">Vassal</th><td>${vassal?.seated ? `crew ${vassal.crew ?? 0}` : '—'}</td><td colspan="4">${work}</td><td>${go}</td></tr>`;
}

export function provinceMarkup(data) {
  const { towns, seated, vacant, unlisted, needs } = seatsOf(data);
  const order = escapeMarkup(data.order || 'own judgement');
  const others = (n, role) => n > 0 ? `<span class="chip">${n} more ${role}${n === 1 ? '' : 's'}</span>` : '';
  const chips = `<span class="chip ord">${order}${data.held ? ' · held by the King' : ''}</span>`
    + others(unlisted, 'Steward') + others(data.vassals - (data.vassal?.seated || data.vassal?.training ? 1 : 0), 'Vassal')
    + (needs ? `<span class="chip warn" id="province-needs">${needs} ungoverned ${needs === 1 ? 'need' : 'needs'}</span>` : '')
    + `<span class="chip">${income(data.income)} / min</span>`
    + (data.waits ?? []).map(line => `<span class="chip warn wait">${escapeMarkup(line)}</span>`).join('');
  // A Castle outside the current view can be absent while the province
  // reports its Vassals. Avoid a contradictory vacancy in either tab.
  const showCastle = data.vassal || !data.vassals;
  const tiles = seated.map(seatTile).join('') + vacant.map(vacantTile).join('') + (showCastle ? vassalTile(data.vassal) : '');
  const wanted = vacant.length ? `<li>${vacant.length} vacant Steward ${vacant.length === 1 ? 'seat' : 'seats'}${vacant.find(Boolean) ? `<button type="button" class="plank" data-train="${vacant.find(Boolean).id}">Train Steward</button>` : ' (a finished Town Center without a Steward is needed)'}</li>` : '';
  const noVassal = data.capacity >= 2 && !data.vassals && !data.vassal?.seated && !data.vassal?.training ? '<li>No Vassal for the province works</li>' : '';
  return `<div id="province-head"><b>Province ${data.province}</b>${chips}</div>
    <div id="province-seats" role="list">${tiles}</div>
    <div id="province-table"><table><thead><tr><th>Town</th><th>Steward</th><th>Villagers</th><th>Focus</th><th>Status</th><th>At</th><th></th></tr></thead>
    <tbody>${towns.map(row).join('')}${showCastle ? vassalRow(data.vassal) : ''}</tbody></table>
    <ul id="province-needs-list" aria-label="Ungoverned needs">${wanted}${noVassal || (wanted ? '' : '<li>Nothing ungoverned</li>')}</ul></div>`;
}

export function initProvince(send) {
  const view = mountPanel('province-view');
  let shown = '';
  view.addEventListener('click', event => {
    const train = event.target.closest('[data-train]');
    const jump = event.target.closest('[data-jump]');
    if (train?.dataset.train) send(18, 14, Number(train.dataset.train));
    else if (jump) send(14, 0, Number(jump.dataset.jump));
  });
  return data => {
    view.hidden = !data;
    const html = data ? provinceMarkup(data) : '';
    if (html === shown) return;
    shown = html;
    view.innerHTML = html;
  };
}
