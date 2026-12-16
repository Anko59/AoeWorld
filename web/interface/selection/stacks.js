// One stack per unit kind for multi-unit selections (Task #1996, Overview):
// portrait, count and a health histogram, folding by class past eight kinds.
// Classes mirror `SquadKind::for_unit` (crates/protocol/src/gameplay.rs),
// extended with Villagers, Monks, Ships and Other for kinds it leaves out.
// Clicking a kind stack reuses the portrait action (16) in its grouped form:
// plain click keeps only that kind, Shift removes it (see buildings.js).
import { escapeMarkup } from '/interface/selection-grid.js';

export const HISTOGRAM_BUCKETS = 5;
export const FOLD_THRESHOLD = 8;

const CLASSES = {
  Infantry: ['Militia', 'ManAtArms', 'LongSwordsman', 'Spearman', 'Pikeman',
    'TwoHandedSwordsman', 'Champion', 'Halberdier'],
  Archers: ['Archer', 'Crossbowman', 'Arbalester', 'Skirmisher', 'EliteSkirmisher',
    'HandCannoneer', 'CavalryArcher', 'HeavyCavalryArcher'],
  Cavalry: ['Knight', 'Cavalier', 'Paladin', 'Scout', 'LightCavalry', 'Hussar',
    'CamelRider', 'HeavyCamelRider'],
  Siege: ['Mangonel', 'Onager', 'SiegeOnager', 'BatteringRam', 'CappedRam',
    'SiegeRam', 'Scorpion', 'HeavyScorpion', 'BombardCannon', 'Trebuchet',
    'TrebuchetUnpacked', 'Petard'],
  Ships: ['FishingShip', 'Galley', 'FireShip', 'DemolitionShip', 'TransportShip',
    'WarGalley', 'TradeCog', 'FireGalley', 'FastFireShip', 'DemolitionRaft',
    'HeavyDemolitionShip', 'Galleon', 'CannonGalleon', 'EliteCannonGalleon',
    'Hulk', 'WarHulk', 'Carrack', 'CatapultGalleon'],
  Monks: ['Monk', 'Abbot'],
  Villagers: ['Villager'],
};
const CLASS_OF = new Map(Object.entries(CLASSES)
  .flatMap(([label, kinds]) => kinds.map(kind => [kind, label])));
export const classOfKind = kind => CLASS_OF.get(kind) ?? 'Other';
export const CLASS_ORDER = [...Object.keys(CLASSES), 'Other'];

// Bucket index 0 is the most hurt, the last the healthiest (full hp lands in it).
export function healthHistogram(units, buckets = HISTOGRAM_BUCKETS) {
  const counts = Array(buckets).fill(0);
  for (const unit of units) {
    const ratio = unit.maxHp > 0 ? Math.min(1, Math.max(0, (unit.hp ?? 0) / unit.maxHp)) : 0;
    counts[Math.min(buckets - 1, Math.floor(ratio * buckets))]++;
  }
  return counts;
}

// One entry per kind (and tint, as in groupUnits): villagers first, then the
// largest counts, then name, so the order is stable between HUD updates.
export function kindStacks(units) {
  const groups = new Map();
  for (const unit of units) {
    const key = `${unit.kind}|${unit.tint ?? ''}`;
    const group = groups.get(key);
    if (group) { group.count++; group.units.push(unit); } else {
      groups.set(key, { ...unit, count: 1, units: [unit], name: unit.name ?? unit.kind });
    }
  }
  const rank = group => (group.kind === 'Villager' ? 0 : 1);
  return [...groups.values()].sort((a, b) =>
    rank(a) - rank(b) || b.count - a.count || a.name.localeCompare(b.name));
}

// Past the threshold, kinds fold into class stacks (members kept for unfolding).
export function foldedStacks(stacks) {
  const byClass = new Map();
  for (const stack of stacks) {
    const label = classOfKind(stack.kind);
    const group = byClass.get(label);
    if (group) {
      group.count += stack.count;
      group.units.push(...stack.units);
      group.members.push(stack);
    } else {
      byClass.set(label, { ...stack, label, count: stack.count, units: [...stack.units], members: [stack] });
    }
  }
  return CLASS_ORDER.filter(label => byClass.has(label)).map(label => byClass.get(label));
}

const barColour = bucket => `hsl(${Math.round(bucket / (HISTOGRAM_BUCKETS - 1) * 120)} 70% 45%)`;
function histogram(units) {
  const counts = healthHistogram(units);
  const peak = Math.max(1, ...counts);
  const bars = counts.map((count, bucket) =>
    `<i class="stack-bar" data-bucket="${bucket}" data-count="${count}" style="--h:${Math.round(count / peak * 100)}%;--c:${barColour(bucket)}" aria-hidden="true"></i>`).join('');
  return `<span class="stack-histogram" aria-label="health">${bars}</span>`;
}

const kindButton = (stack, iconHtml) => {
  const name = escapeMarkup(stack.name);
  return `<button type="button" class="army-stack" data-stack-kind="${escapeMarkup(stack.kind)}" data-unit-id="${stack.units[0].id}" data-count="${stack.count}" title="${name} x${stack.count} · click: select only these · Shift+click: remove them" aria-label="${name} ${stack.count}"><span class="stack-portrait">${iconHtml}</span><b class="stack-count" aria-hidden="true">${stack.count}</b>${histogram(stack.units)}<span class="stack-label">${name}</span></button>`;
};

function classButton(group, expanded, iconHtml) {
  const label = escapeMarkup(group.label);
  return `<button type="button" class="army-stack army-class" data-class="${label}" data-count="${group.count}" aria-expanded="${expanded}" title="${label} x${group.count} · ${group.members.length} types" aria-label="${label} ${group.count}"><span class="stack-portrait">${iconHtml}</span><b class="stack-count" aria-hidden="true">${group.count}</b>${histogram(group.units)}<span class="stack-label">${label}</span></button>`;
}

// Per-container state: the latest units/icon plus which classes are unfolded.
// Unfolding resets when the set of kinds changes, so a stale class never opens.
const states = new WeakMap();

function paint(container, state) {
  const stacks = kindStacks(state.units);
  const iconFor = stack => {
    const key = `${stack.kind}|${stack.tint ?? ''}`;
    if (!state.icons.has(key)) state.icons.set(key, state.icon(stack.kind, stack.tint));
    return state.icons.get(key);
  };
  if (stacks.length <= FOLD_THRESHOLD) {
    container.innerHTML = stacks.map(stack => kindButton(stack, iconFor(stack))).join('');
    return;
  }
  const html = [];
  for (const group of foldedStacks(stacks)) {
    const expanded = state.unfolded.has(group.label);
    html.push(classButton(group, expanded, iconFor(group)));
    if (expanded) html.push(...group.members.map(stack => kindButton(stack, iconFor(stack))));
  }
  container.innerHTML = html.join('');
}

export function renderStacks(container, units, icon) {
  let state = states.get(container);
  if (!state) {
    state = { units: [], icon, icons: new Map(), unfolded: new Set(), kinds: '' };
    states.set(container, state);
    container.addEventListener('click', event => {
      const button = event.target.closest('.army-class');
      if (!button) return;
      const label = button.dataset.class;
      if (state.unfolded.has(label)) state.unfolded.delete(label);
      else state.unfolded.add(label);
      paint(container, state);
    });
  }
  const kinds = [...new Set(units.map(unit => unit.kind))].sort().join(',');
  if (kinds !== state.kinds) { state.kinds = kinds; state.unfolded.clear(); }
  state.units = units; state.icon = icon; state.icons = new Map();
  container.hidden = units.length === 0;
  if (units.length) paint(container, state);
  else container.replaceChildren();
}
