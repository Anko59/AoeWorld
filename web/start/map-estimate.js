import { wholeWorldSide } from './world-picker.js';

const number = value => value.toLocaleString(undefined, { maximumFractionDigits: 3 });

function duration(seconds) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor(seconds / 60) % 60;
  const remainder = seconds % 60;
  const parts = [];
  if (hours) parts.push(`${hours} h`);
  if (minutes) parts.push(`${minutes} min`);
  if (remainder || !parts.length) parts.push(`${remainder} s`);
  return parts.join(' ');
}

export function createMapEstimate(el, readJson, picker) {
  const tiles = el('map-tiles');
  const crossing = el('map-crossing');
  const enemy = el('enemy-distance');
  const note = el('map-estimate-note');
  let timer;
  let revision = 0;
  let footprintKey;
  let footprint;
  let projecting = false;
  let queuedProjection;

  async function project(request, key, effectiveSide) {
    queuedProjection = { request, key, effectiveSide };
    if (projecting) return;
    projecting = true;
    while (queuedProjection) {
      const next = queuedProjection;
      queuedProjection = null;
      if (next.key !== footprintKey) continue;
      try {
        const value = await readJson(await fetch('/maps/footprint', {
          method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(next.request),
        }));
        if (next.key !== footprintKey) continue;
        footprint = value.points;
        picker.preview(next.effectiveSide, footprint);
        note.textContent = `${number(next.effectiveSide / 1000)} km of real landscape per side.`;
      } catch {
        if (next.key === footprintKey) note.textContent += ' Approximate outline.';
      }
    }
    projecting = false;
  }

  return (request, opponents, error) => {
    const current = ++revision;
    clearTimeout(timer);
    const key = request ? JSON.stringify(request) : null;
    if (key !== footprintKey) {
      footprintKey = key;
      footprint = null;
      picker.preview(null, null);
    }
    note.textContent = error ?? `${number(request.requested_side_meters / 1000)} km selected. Updating estimate…`;
    tiles.textContent = crossing.textContent = enemy.textContent = '';
    if (!request) return;
    timer = setTimeout(async () => {
      try {
        const value = await readJson(await fetch(`/maps/estimate?opponents=${opponents}`, {
          method: 'POST', headers: { 'Content-Type': 'application/json' }, body: key,
        }));
        if (current !== revision) return;
        const side = number(value.tiles_per_side);
        tiles.textContent = `${side} × ${side} tiles`;
        crossing.textContent = `Villager crossing: ${duration(value.villager_crossing_seconds)}`;
        enemy.textContent = value.mean_nearest_enemy_tiles == null
          ? 'No opponents'
          : `Mean nearest enemy start: ~${number(value.mean_nearest_enemy_tiles)} tiles (before terrain)`;
        const world = request.requested_side_meters === wholeWorldSide;
        const realSide = world ? 'Whole world in a square projection. Scale varies with latitude.' : `${number(value.effective_side_meters / 1000)} km of real landscape per side.`;
        const fallback = value.preparation?.mode === 'procedural_fallback';
        note.textContent = fallback ? `${realSide} Uses generated terrain. Approximate outline.` : realSide;
        picker.preview(value.effective_side_meters, footprint);
        if (!world && !fallback && !footprint) project(request, key, value.effective_side_meters);
      } catch (error) {
        if (current === revision) note.textContent = error.message || 'The map estimate is unavailable.';
      }
    }, 250);
  };
}
