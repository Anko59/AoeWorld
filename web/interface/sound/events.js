import { isBuilding, portraitIds, unitKind } from '../menu/catalog.js';
import managers from '../menu/manager-icons.js';
import { active, answers, cue } from './mixer.js';

// Positions in a unit's row of the pack's sound list (crates/assets/src/wwise/catalogue.rs).
const [MADE, SELECT, ATTACK, MOVE, HIT, DIE, WORK] = [0, 1, 2, 3, 4, 5, 6];
// The pack may hold rows of its own for a villager at a job: Villager-wood and so on.
const jobs = Object.fromEntries(Object.entries({ wood: 'wood', chop: 'wood', gold: 'mine', stone: 'mine', food: 'forage',
  forage: 'forage', hunt: 'hunt', meat: 'herd', fish: 'fish', build: 'build', repair: 'repair', Farming: 'farm',
  Seeding: 'farm', Building: 'build', Hunting: 'hunt', Shepherding: 'herd', Fishing: 'fish' })
  .map(([name, job]) => [name, 'Villager-' + job]));
const wildlife = new Set(['Sheep', 'Deer', 'Wolf', 'Boar']);
const work = new Set(['Gathering', 'Farming', 'Seeding', 'Hunting', 'Shepherding']);
const JINGLE_SECONDS = 20; // later the match is loaded, not new
let selected, previous = [], nextWorld = 0, queue, greeted;
let living = new Set(), below = 208, blows = 0, lastCry = -Infinity;
const dropped = new Map(); // cancelled queue entries: when
const heard = new Map(); // fighters by kind: when their blow was last chosen

const civOf = player => window.aoeCivilisations?.nameOf?.(player)?.replace(/[^a-z0-9]/gi, '');
const mapZoom = () => Number(document.getElementById('minimap').dataset.zoom ?? 1);
const playing = () => active() && document.body.dataset.startState === 'game' && document.body.dataset.paused !== 'true';
const native = (kind, field) => [portraitIds[kind] ?? -1, field];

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

function reply(event, actor, rows) {
  const civ = civOf(actor.player), kind = actor.kind;
  const family = isBuilding(kind) ? 'building' : Object.hasOwn(managers, kind) ? 'manager'
    : wildlife.has(kind) ? 'animal' : 'unit';
  const keys = civ ? [event + '-' + kind + '-' + civ, event + '-' + family + '-' + civ] : [];
  cue('Replies', [...keys, event + '-' + kind, ...rows, event + '-' + family, event], 140, { civ });
}

export function initOrderSounds(scene) {
  // Renderer fallback replaces the canvas, so resolve it on every press.
  document.addEventListener('pointerdown', event => {
    if (event.target !== scene()) return;
    const { orderMode: mode, commandCursor, gatherKind } = scene().dataset;
    if (event.button === 2 && mode !== 'build' && mode !== 'role') orderSound(gatherKind || commandCursor);
    if (event.button === 0 && mode && mode !== 'attack-move' && mode !== 'patrol') orderSound(mode);
  }, true);
}

/** `target` is what the pointer promised: attack, chop, build and so on. */
export function orderRows(kind, target) {
  if (kind === 'Villager' && jobs[target]) return [[jobs[target], ATTACK], native(kind, MOVE)];
  return target === 'attack' || target === 'convert' || target === 'hunt'
    ? [native(kind, ATTACK), native(kind, MOVE)] : [native(kind, MOVE), native(kind, ATTACK)];
}

export function orderSound(target) {
  if (selected?.owned && active()) reply('order', selected, orderRows(selected.kind, target));
}

export function alertSound(alert) {
  cue('Alerts', ['alert-' + alert.kind, alert.urgency === 'Urgent' ? 'urgent' : 'alert', 'alert'], 1500);
}

// A crowd contributes at most one work sound, one impact and one death per sample.
// The four nearest kinds of fighters take turns, so a mixed battle has several weapons.
// Only one seen `living` a sample ago dies now; other bodies came into view with the camera.
export function nearest(actors, width, height, zoom, living = new Set(), blows = new Map()) {
  const points = {};
  if (zoom < 0.15) return [];
  for (const actor of actors) {
    const { id, x, y, hp, task, kind, player } = actor;
    if (x <= 0 || y <= 54 || x >= width || y >= height) continue;
    // Buildings encode empty/busy production queues as tasks 5/6.
    if (isBuilding(kind)) continue;
    const death = task === 'Dying';
    if (death ? !living.has(id) : hp <= 0) continue;
    const combat = task === 'Attacking';
    if (!combat && zoom < 0.5) continue;
    const pan = 2 * x / width - 1;
    const distance = pan ** 2 + (2 * (y - 54) / (height - 54) - 1) ** 2;
    const slot = death ? 'death' : combat ? kind : 'job';
    if (distance >= (points[slot]?.distance ?? Infinity)) continue;
    const key = death ? 'death' : combat ? 'battle' : task === 'Building' ? 'build' : task === 'Fishing' ? 'water'
      : work.has(task) ? 'work' : wildlife.has(kind) ? 'animal' : null;
    if (!key) continue;
    points[slot] = { key, kind, distance, pan, player, rows: rowsOf(key, actor) };
  }
  const sorted = Object.values(points).sort((a, b) => a.distance - b.distance);
  const turn = point => blows.get(point.kind) ?? 0;
  const [blow] = sorted.filter(p => p.key === 'battle').slice(0, 4).sort((a, b) => turn(a) - turn(b));
  if (blow) blows.set(blow.kind, Math.max(0, ...blows.values()) + 1);
  return sorted.filter(p => p.key !== 'battle' || p === blow);
}

function rowsOf(key, { kind, task, load }) {
  if (key === 'death') return [native(kind, DIE)];
  if (key === 'battle') return [native(kind, HIT)];
  if (key === 'animal') return [native(kind, SELECT)];
  if (kind !== 'Villager') return [native(kind, WORK)];
  const job = jobs[task] ?? jobs[load?.[0]];
  return job ? [[job, WORK], [job, HIT]] : [];
}

// Blows carry a battle: a death waits for three of them, or for a quiet while.
export const mayCry = (blows, since) => blows >= 3 || since >= 5000;

/** The client tells each finished building that fell, and where on the screen its middle is. */
export function collapseSound(kind, x, y) {
  const zoom = mapZoom(), width = innerWidth, height = innerHeight - below;
  if (!playing() || zoom < 0.15 || x <= 0 || y <= 54 || x >= width || y >= height) return;
  cue('World', ['collapse-' + kind, native(kind, DIE), 'collapse'], 700,
    { pan: 2 * x / width - 1, volume: Math.min(1, zoom * 2), place: 'collapse' });
}

/** The player took this entry off a queue; with `batch` also others of its kind. */
export function cancelled(low, high, batch) {
  const now = performance.now(), entries = queue?.entries ?? [];
  const kind = entries.find(e => e[0] === low && e[1] === high)?.[2];
  dropped.set(low + ',' + high, now);
  if (batch) for (const e of entries) if (e[2] === kind) dropped.set(e[0] + ',' + e[1], now);
}

/** The kind that left the selected building's queue because its training ended. */
export function finished(before, next, building, dropped = new Map(), now = 0) {
  const [entry] = before?.entries ?? [];
  if (!entry || before.elapsed < before.total * 0.8) return;
  if (now - (dropped.get(entry[0] + ',' + entry[1]) ?? -Infinity) < 3000) return;
  // Only a finished head moves the others up; a cancelled one behind it does not.
  if (next ? next.id !== before.id || next.entries.length !== before.entries.length - 1 ||
      String(next.entries[0]) === String(entry) : building !== before.id) return;
  return unitKind(entry[2]);
}

function trained(next) {
  const kind = selected?.owned && finished(queue, next, selected.id, dropped, performance.now());
  queue = next;
  if (kind) cue('Replies', ['made-' + kind, native(kind, MADE)], 400, { civ: civOf(selected.player) });
}

export function soundUpdate(state, bottom) {
  const first = state.selected[0];
  const before = previous;
  selected = first;
  previous = state.selected;
  below = bottom;
  if (!playing()) {
    living = new Set(); // what falls unheard is old news later
    return;
  }
  if (first && addedMember(before, previous)) reply('select', first, [native(first.kind, SELECT)]);
  trained(state.queue);
  const now = performance.now();
  if (now < nextWorld) return;
  nextWorld = now + 500;
  const civ = window.aoeCivilisations?.viewerName?.()?.replace(/[^a-z0-9]/gi, '');
  if (civ && state.seconds < JINGLE_SECONDS && !greeted && answers(['jingle'])) {
    greeted = true;
    cue('Alerts', ['jingle'], 60_000, { civ });
  } else if (state.seconds >= JINGLE_SECONDS) greeted = false;
  const zoom = mapZoom();
  const width = innerWidth, height = innerHeight - bottom;
  for (const { key, kind, distance, pan, player, rows } of nearest(state.actors, width, height, zoom, living, heard)) {
    const cooldown = key === 'animal' ? 8000 : key === 'battle' ? 500 : key === 'death' ? 400 : 1300;
    const death = key === 'death';
    if (death && !mayCry(blows, now - lastCry)) continue;
    // A blow carries further than other sounds of the world.
    const near = key === 'battle' ? 1 + distance / 2 : 1 + distance;
    cue('World', [key + '-' + kind, ...rows, key], cooldown, { pan, civ: civOf(player), place: death ? 'death' : undefined,
      volume: Math.min(1, zoom * 2) * (death ? 0.7 : 1) / near }).then(played => {
      if (played && key === 'battle') blows++;
      if (played && death) [blows, lastCry] = [0, performance.now()];
    });
  }
  living = new Set(state.actors.filter(a => a.hp > 0).map(a => a.id));
}
