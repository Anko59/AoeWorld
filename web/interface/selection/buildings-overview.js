import { artReady, entityIcon, icon } from '/interface/ui-art.js';
import { buildingKind, names, techArt, techTitle, unitKind } from '../menu/catalog.js';
import { byId, escapeMarkup } from '../menu/render.js';

// Overview for several selected production buildings (Task #2006, mockup O09):
// one row per building type - icon, "Barracks x4", portraits with counts of the
// units being trained, a progress bar for the type, and an idle-count chip.
// The per-building queues stay in Details (#training-multi in production.js).
// Queue entries give no per-entry durations beyond the head item's elapsed /
// total, so a type's progress is the mean head progress of its busy buildings
// and there is no "ends at" time to show.

const entryName = kind => kind < 0 ? techTitle(-kind - 1) : names[unitKind(kind)] ?? 'Civilisation unit';
const entryIcon = kind => kind < 0 ? icon('technologies', techArt(-kind - 1), 'technology') : entityIcon(unitKind(kind));
const percentDone = row => Math.floor((row.elapsed ?? 0) / Math.max(1, row.total ?? 0) * 100);

// Collapse one row per building into one row per building type, keeping
// first-appearance order. `trained` counts queue entries by unit/tech kind.
export function groupTrainingRows(rows) {
  const types = new Map();
  for (const row of rows) {
    let type = types.get(row.kind);
    if (!type) {
      type = { kind: row.kind, count: 0, idle: 0, trained: new Map(), progress: 0, busy: 0 };
      types.set(row.kind, type);
    }
    type.count += 1;
    if (!row.entries.length) type.idle += 1;
    else {
      type.busy += 1;
      type.progress += percentDone(row);
    }
    for (const entry of row.entries) type.trained.set(entry[2], (type.trained.get(entry[2]) ?? 0) + 1);
  }
  for (const type of types.values()) type.progress = type.busy ? Math.round(type.progress / type.busy) : 0;
  return [...types.values()];
}

function rowMarkup(type) {
  const site = escapeMarkup(names[buildingKind(type.kind)] ?? 'Civilisation building');
  const portraits = [...type.trained].map(([kind, count]) => {
    const name = escapeMarkup(entryName(kind));
    return `<span class="bov-prod" title="${name} ×${count}" aria-label="${name} ×${count}">${entryIcon(kind)}<b class="bov-count">${count}</b></span>`;
  }).join('');
  const idle = type.idle ? `<span class="bov-idle chip warn">${type.idle} idle</span>` : '';
  return `<div class="bov-row" data-building-kind="${type.kind}">
    <span class="bov-icon" title="${site}">${entityIcon(buildingKind(type.kind))}</span>
    <b class="bov-name">${site} ×${type.count}</b>
    <span class="bov-prods">${portraits}</span>
    <progress class="bov-progress" max="100" value="${type.progress}" aria-label="${site} training progress"></progress>
    ${idle}
  </div>`;
}

export function buildingsOverview() {
  const host = byId('buildings-overview');
  const multi = byId('training-multi');
  let groups = [], paintedKey = '';

  function paint() {
    const shown = centre.dataset.view === 'overview' && groups.length > 0;
    host.hidden = !shown;
    // The per-building detail board owns the same slot in the Details view.
    if (multi) multi.hidden = shown || !groups.length;
    if (!groups.length && paintedKey) {
      host.replaceChildren();
      paintedKey = '';
    }
    if (!shown) return shown;
    const key = JSON.stringify(groups.map(({ id, kind, entries }) => [id, kind, entries]));
    if (key !== paintedKey) {
      paintedKey = key;
      host.innerHTML = groupTrainingRows(groups).map(rowMarkup).join('');
    } else {
      // Same queues: only head progress moved, so update the bars of the
      // rows already painted for these types instead of rebuilding icons.
      const progress = groupTrainingRows(groups).map(type => type.progress);
      host.querySelectorAll('.bov-progress').forEach((bar, i) => { if (progress[i] != null) bar.value = progress[i]; });
    }
    return shown;
  }

  // The Overview | Details tabs live in centre.js; repaint when they flip.
  const centre = byId('selection');
  if (centre && typeof MutationObserver !== 'undefined') {
    new MutationObserver(() => { if (groups.length) paint(); }).observe(centre, { attributes: true, attributeFilter: ['data-view'] });
  }
  artReady.then(() => { paintedKey = ''; paint(); });

  return groupsIn => {
    groups = groupsIn;
    return paint();
  };
}
