import { icon } from '/interface/ui-art.js';

// Villager job tiles for the selection centre's Overview (#2000, mock O03):
// one tile per job the selected villagers are doing. Job codes match Rust's
// selection::job_of so a tile click can narrow the selection to that job.

export const JOBS = [
  { key: 'food', label: 'Food', colour: '#c0462f' },
  { key: 'wood', label: 'Wood', colour: '#7a5a32' },
  { key: 'gold', label: 'Gold', colour: '#d9a441' },
  { key: 'stone', label: 'Stone', colour: '#8d8f94' },
  { key: 'building', label: 'Building', colour: '#3b6fb5' },
  { key: 'idle', label: 'Idle', colour: '#a3311f' },
];
const FOOD_JOBS = new Set(['Farming', 'Hunting', 'Shepherding', 'Fishing']);

// The job of one selected villager, from the task and carried/gathering
// resource the HUD reports. Mirrors selection::job_of in Rust exactly, so a
// tile always selects the villagers counted on it.
export function jobOf(actor) {
  if (actor.task === 'Building' || actor.task === 'Seeding') return 'building';
  if (actor.task === 'Idle') return 'idle';
  const resource = JOBS.some(job => job.key === actor.resource) ? actor.resource
    : FOOD_JOBS.has(actor.task) ? 'food' : '';
  return resource || 'idle';
}

export function villagerSelection(selected) {
  return selected.length > 1 && selected.every(actor =>
    actor.kind === 'Villager' && actor.owned && actor.hp > 0);
}

export function jobCounts(selected) {
  const counts = new Map(JOBS.map(job => [job.key, 0]));
  for (const actor of selected) counts.set(jobOf(actor), counts.get(jobOf(actor)) + 1);
  return JOBS.filter(job => counts.get(job.key) > 0)
    .map(job => ({ ...job, count: counts.get(job.key) }));
}

const IDLE_ICON = '<svg viewBox="0 0 24 24" width="30" height="30" aria-hidden="true"><circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2"/><path d="M9 9v6m6-6v6" stroke="currentColor" stroke-width="2"/></svg>';
const tileIcon = job => job.key === 'idle' ? IDLE_ICON
  : job.key === 'building' ? icon('commands', 'build', 'towncenter')
  : icon('resources', job.key, job.key);

// Income per minute for a job tile: the player's recent-delivery income for
// that resource, shared by the villagers doing it (the HUD has no
// per-selection delivery total). Builders and idle villagers show "select".
function tileDetail(job, hud) {
  if (job.key === 'building' || job.key === 'idle') return 'select';
  const workers = hud?.workers?.[['wood', 'food', 'gold', 'stone'].indexOf(job.key)];
  const income = hud?.income?.[job.key];
  if (!workers || income == null) return 'select';
  return `${Math.round(income * job.count / workers)}/min`;
}

let paintedKey = '';

// Renders the job tiles into #villager-jobs, or hides the slot when the
// selection is not owned villagers only. `onSelect(jobIndex)` narrows the
// selection in Rust (menu command 29).
export function renderVillagerJobs(selected, hud, onSelect) {
  const host = document.getElementById('villager-jobs');
  if (!host) return;
  if (!villagerSelection(selected)) {
    host.hidden = true;
    host.replaceChildren();
    paintedKey = '';
    return;
  }
  const jobs = jobCounts(selected);
  const key = JSON.stringify([jobs, hud?.income, hud?.workers]);
  host.hidden = false;
  if (key === paintedKey) return;
  paintedKey = key;
  const tiles = jobs.map(job => {
    const tile = document.createElement('button');
    tile.type = 'button';
    tile.className = 'job-tile' + (job.key === 'idle' ? ' warn' : '');
    tile.dataset.job = job.key;
    tile.style.setProperty('--c', job.colour);
    tile.setAttribute('aria-label', `Select ${job.count} ${job.label} villagers`);
    tile.innerHTML = `${tileIcon(job)}<b>${job.count}</b><span>${job.label}</span><small>${tileDetail(job, hud)}</small>`;
    tile.addEventListener('click', () => onSelect(JOBS.findIndex(entry => entry.key === job.key)));
    return tile;
  });
  host.replaceChildren(...tiles);
}
