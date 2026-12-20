// The army stacks' data (Task #1996): one pass over the selected actors builds
// one record per unit kind (count, 10-bucket health histogram, hurt count,
// idle count, work strip, summed stats); class folding and the army strength
// block derive from those records, never from the actors again, so a
// 2,400-unit selection costs one loop and no per-unit objects.
import units from '/interface/menu/units.js';
import { jobOf, JOBS } from '/interface/selection/jobs.js';

export const BUCKETS = 10;
export const FOLD_THRESHOLD = 8;

// Class of each built-in kind (mirrors `SquadKind::for_unit` in
// crates/protocol/src/gameplay.rs, plus Villagers, Monks, Ships and Other).
const CLASSES = {
  Villagers: ['Villager'],
  Infantry: ['Militia', 'ManAtArms', 'LongSwordsman', 'Spearman', 'Pikeman',
    'TwoHandedSwordsman', 'Champion', 'Halberdier'],
  Ranged: ['Archer', 'Crossbowman', 'Arbalester', 'Skirmisher', 'EliteSkirmisher',
    'HandCannoneer', 'CavalryArcher', 'HeavyCavalryArcher'],
  Cavalry: ['Knight', 'Cavalier', 'Paladin', 'Scout', 'LightCavalry', 'Hussar',
    'CamelRider', 'HeavyCamelRider'],
  Siege: ['Mangonel', 'Onager', 'SiegeOnager', 'BatteringRam', 'CappedRam',
    'SiegeRam', 'Scorpion', 'HeavyScorpion', 'BombardCannon', 'Trebuchet',
    'TrebuchetUnpacked', 'Petard'],
  Monks: ['Monk', 'Abbot'],
  Ships: ['FishingShip', 'Galley', 'FireShip', 'DemolitionShip', 'TransportShip',
    'WarGalley', 'TradeCog', 'FireGalley', 'FastFireShip', 'DemolitionRaft',
    'HeavyDemolitionShip', 'Galleon', 'CannonGalleon', 'EliteCannonGalleon',
    'Hulk', 'WarHulk', 'Carrack', 'CatapultGalleon'],
};
const CLASS_OF = new Map(Object.entries(CLASSES).flatMap(([label, kinds]) => kinds.map(kind => [kind, label])));
export const CLASS_ORDER = [...Object.keys(CLASSES), 'Other'];
export const classOfKind = kind => CLASS_OF.get(kind) ?? 'Other';

// Seconds between two attacks, from the unit table ([period cs, speed]).
const PERIOD = new Map(units.map(row => [row[1], row[9][0]]));
export const attackPeriod = kind => (PERIOD.get(kind) ?? 0) / 100;

// Bucket 0 holds the most hurt (below 10% health), the last the healthiest;
// full health lands in the last bucket.
export function bucketOf(hp, maxHp, buckets = BUCKETS) {
  if (!(maxHp > 0)) return 0;
  const ratio = hp <= 0 ? 0 : hp >= maxHp ? 1 : hp / maxHp;
  return Math.min(buckets - 1, Math.floor(ratio * buckets));
}

const JOB_INDEX = new Map(JOBS.map((job, index) => [job.key, index]));
const blank = (actor, tint) => ({
  kind: actor.kind, name: actor.name ?? actor.kind, tint, count: 0, firstId: actor.id, sample: actor,
  hist: new Array(BUCKETS).fill(0), hurt: 0, hp: 0, maxHp: 0, attack: 0, melee: 0, pierce: 0,
  dps: 0, idle: 0, carried: 0, capacity: 0, jobs: new Array(JOBS.length).fill(0), members: null,
});

// One record per kind and tint, in the order the stacks show: villagers first,
// then the largest counts, then name, so the order is stable between updates.
export function analyse(selected, tintOf = () => '') {
  const records = new Map();
  // A selection is nearly always one player's: the tint is recomputed only when
  // the owner or colour changes, and a kind's record is found by its name alone
  // unless a second tint of that kind shows up (`kind|tint` then).
  let player, colour, owned, tint = '', first = true;
  for (const actor of selected) {
    if (first || actor.player !== player || actor.colour !== colour || actor.owned !== owned) {
      ({ player, colour, owned } = actor);
      tint = tintOf(actor);
      first = false;
    }
    let record = records.get(actor.kind);
    if (record && record.tint !== tint) {
      const key = actor.kind + '|' + tint;
      record = records.get(key);
      if (!record) { record = blank(actor, tint); records.set(key, record); }
    } else if (!record) {
      record = blank(actor, tint);
      records.set(actor.kind, record);
    }
    record.count++;
    record.hist[bucketOf(actor.hp, actor.maxHp)]++;
    if (actor.hp < actor.maxHp) record.hurt++;
    record.hp += actor.hp; record.maxHp += actor.maxHp;
    record.attack += actor.attack; record.melee += actor.melee; record.pierce += actor.pierce;
    if (actor.task === 'Idle') record.idle++;
    if (actor.kind === 'Villager') {
      record.carried += actor.amount ?? 0; record.capacity += actor.capacity ?? 0;
      record.jobs[JOB_INDEX.get(jobOf(actor))]++;
    }
  }
  for (const record of records.values()) {
    const period = attackPeriod(record.kind);
    record.dps = period > 0 ? record.attack / period : 0;
  }
  return [...records.values()].sort(order);
}
const order = (a, b) => (a.kind === 'Villager' ? 0 : 1) - (b.kind === 'Villager' ? 0 : 1)
  || b.count - a.count || a.name.localeCompare(b.name);

// Past the threshold, kinds fold into class records that keep their members.
export function foldClasses(stacks) {
  const byClass = new Map();
  for (const stack of stacks) {
    const label = classOfKind(stack.kind);
    let group = byClass.get(label);
    if (!group) {
      group = { ...blank(stack.sample, stack.tint), label, name: label, kind: stack.kind, members: [],
        hist: new Array(BUCKETS).fill(0), jobs: new Array(JOBS.length).fill(0), firstId: stack.firstId };
      byClass.set(label, group);
    }
    group.members.push(stack);
    for (const field of ['count', 'hurt', 'hp', 'maxHp', 'attack', 'melee', 'pierce', 'dps', 'idle', 'carried', 'capacity']) {
      group[field] += stack[field];
    }
    stack.hist.forEach((n, i) => { group.hist[i] += n; });
    stack.jobs.forEach((n, i) => { group.jobs[i] += n; });
  }
  const groups = [...byClass.values()];
  for (const group of groups) group.members.sort(order);
  return groups.sort((a, b) =>
    (a.label === 'Villagers' ? 0 : 1) - (b.label === 'Villagers' ? 0 : 1) || b.count - a.count
    || CLASS_ORDER.indexOf(a.label) - CLASS_ORDER.indexOf(b.label));
}

// Health left, damage per second and the hurt count of the whole selection.
export function strength(stacks) {
  const total = { count: 0, hp: 0, maxHp: 0, dps: 0, hurt: 0, idle: 0 };
  for (const stack of stacks) for (const field of Object.keys(total)) total[field] += stack[field];
  return { ...total, healthLeft: total.maxHp ? Math.round(100 * total.hp / total.maxHp) : 0 };
}

export const healthPercent = stack => stack.maxHp ? Math.round(100 * stack.hp / stack.maxHp) : 0;
