import { isBuilding } from '../menu/catalog.js';
import managers from '../menu/manager-icons.js';
import { active, cue } from './mixer.js';

const wildlife = new Set(['Sheep', 'Deer', 'Wolf', 'Boar']);
const work = new Set(['Gathering', 'Farming', 'Seeding', 'Hunting', 'Shepherding']);
let selected, previous = [], nextWorld = 0;

// The HUD preserves selection order. Losing members cannot add a new ID.
export function addedMember(before, after) {
  if (after.length > before.length) return true;
  let at = 0;
  for (const actor of after) {
    while (at < before.length && before[at].id !== actor.id) at++;
    if (at === before.length) return true;
    at++;
  }
  return false;
}

function reply(event, actor) {
  const civ = window.aoeCivilisations?.nameOf?.(actor.player)?.replace(/[^a-z0-9]/gi, '');
  const kind = actor.kind;
  const family = isBuilding(kind) ? 'building' : Object.hasOwn(managers, kind) ? 'manager'
    : wildlife.has(kind) ? 'animal' : 'unit';
  const keys = civ ? [event + '-' + kind + '-' + civ, event + '-' + family + '-' + civ] : [];
  cue('Replies', [...keys, event + '-' + kind, event + '-' + family, event], 140);
}

export function initOrderSounds(scene) {
  // Renderer fallback replaces the canvas, so resolve it on every press.
  document.addEventListener('pointerdown', event => {
    if (event.target !== scene()) return;
    const mode = scene().dataset.orderMode;
    if (event.button === 2 && mode !== 'build' && mode !== 'role') orderSound();
    if (event.button === 0 && mode && mode !== 'attack-move' && mode !== 'patrol') orderSound();
  }, true);
}

export function orderSound() {
  if (selected?.owned && active()) reply('order', selected);
}

export function alertSound(alert) {
  cue('Alerts', ['alert-' + alert.kind, alert.urgency === 'Urgent' ? 'urgent' : 'alert', 'alert'], 1500);
}

// A crowd contributes at most one work sound and one impact per sample.
export function nearest(actors, width, height, zoom) {
  let battle, job;
  if (zoom < 0.15) return [];
  for (const actor of actors) {
    const { x, y, hp, task, kind } = actor;
    if (hp <= 0 || x <= 0 || y <= 54 || x >= width || y >= height) continue;
    // Buildings encode empty/busy production queues as tasks 5/6.
    if (isBuilding(kind)) continue;
    const combat = task === 'Attacking';
    if (!combat && zoom < 0.5) continue;
    const pan = 2 * x / width - 1;
    const distance = pan ** 2 + (2 * (y - 54) / (height - 54) - 1) ** 2;
    if (distance >= ((combat ? battle : job)?.distance ?? Infinity)) continue;
    const key = combat ? 'battle' : task === 'Building' ? 'build' : task === 'Fishing' ? 'water'
      : work.has(task) ? 'work' : wildlife.has(kind) ? 'animal' : null;
    if (!key) continue;
    const point = { key, kind, distance, pan };
    if (combat) battle = point;
    else job = point;
  }
  return [battle, job].filter(Boolean).sort((a, b) => a.distance - b.distance);
}

export function soundUpdate(state, bottom) {
  const first = state.selected[0];
  const before = previous;
  selected = first;
  previous = state.selected;
  if (!active() || document.body.dataset.startState !== 'game' || document.body.dataset.paused === 'true') return;
  if (first && addedMember(before, previous)) reply('select', first);
  const now = performance.now();
  if (now < nextWorld) return;
  nextWorld = now + 500;
  const zoom = Number(document.getElementById('minimap').dataset.zoom ?? 1);
  for (const { key, kind, distance, pan } of nearest(state.actors, innerWidth, innerHeight - bottom, zoom)) {
    const cooldown = key === 'animal' ? 8000 : key === 'battle' ? 700 : 1300;
    cue('World', [key + '-' + kind, key], cooldown, pan, Math.min(1, zoom * 2) / (1 + distance));
  }
}
