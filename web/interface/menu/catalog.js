import animals from './roster/animals.js';
import units from './units.js';
import buildings from './buildings.js';
import classes from './classes.js';
import managerIcons from './manager-icons.js';
// The metadata follows protocol order. Rules and eligibility arrive from the game.
const words = text => text.trim().split(/\s+/);
export const trainingKinds = units.map(([, kind]) => kind);
export const buildingKinds = buildings.map(([, kind]) => kind);
export const techKinds = words(`
  Loom TownWatch FeudalAge DoubleBitAxe HorseCollar GoldMining StoneMining
  Wheelbarrow ManAtArms Forging ScaleMailArmor ScaleBardingArmor Fletching
  PaddedArcherArmor CastleAge LongSwordsman Pikeman Crossbowman EliteSkirmisher
  LightCavalry HandCart TownPatrol IronCasting ChainMailArmor ChainBardingArmor
  BodkinArrow LeatherArcherArmor HeavyPlow BowSaw GoldShaftMining Masonry Ballistics
  MurderHoles WarGalley ImperialAge TwoHandedSwordsman Champion Halberdier Arbalester
  Cavalier Paladin Hussar CappedRam SiegeRam Onager BlastFurnace PlateMailArmor
  PlateBardingArmor Bracer RingArcherArmor CropRotation TwoManSaw StoneShaftMining
  Squires Arson Gambesons ThumbRing ParthianTactics Bloodlines Husbandry Architecture
  SiegeEngineers HeatedShot Arrowslits FortifiedWall GuardTower Keep Devotion Faith
  Fervor Sanctity HerbalMedicine Theocracy Illumination BlockPrinting Atonement
  Redemption Heresy Conscription Hoardings Sappers Spies Caravan Guilds Banking
  Coinage TreadmillCrane FishingLines Gillnets Careening DryDock Shipwright
  ClinkerConstruction CarvelHull Siphons Incendiaries HeavyWarships DemolitionShip
  HeavyDemolitionShip EliteCannonGalleon Chemistry HeavyCavalryArcher HeavyCamelRider
  HeavyScorpion SiegeOnager
`);

export const portraitIds = {
  ...Object.fromEntries(units.map(([, kind, , portrait]) => [kind, portrait])),
  ...managerIcons,
  ...Object.fromEntries(buildings.map(([, kind, , portrait]) => [kind, portrait])),
  ...Object.fromEntries(animals.map(([kind, , object]) => [kind, object])),
};
export const techIds = [22,8,101,202,14,55,278,213,222,67,74,81,199,211,102,207,197,100,98,254,249,280,68,76,82,200,212,13,203,182,50,93,322,34,103,217,264,429,237,209,265,428,96,255,257,75,77,80,201,219,12,221,279,215,602,875,437,436,435,39,51,377,380,608,194,140,63,46,45,252,231,441,438,233,230,319,316,439,315,379,321,408,48,15,17,23,54,906,65,374,375,373,908,907,909,910,35,905,244,376,47,218,236,239,320];

const readable = kind => kind.replace(/([a-z])([A-Z])/g, '$1 $2');
export const id = kind => readable(kind).toLowerCase().replaceAll(' ', '-');
export const names = {
  ...Object.fromEntries(techKinds.map(kind => [kind, readable(kind)])),
  ...Object.fromEntries(buildings.map(([, kind, name]) => [kind, name])),
  ...Object.fromEntries(units.map(([, kind, name]) => [kind, name])),
  Spies: 'Spies/Treason', DoubleBitAxe: 'Double-Bit Axe',
  ...Object.fromEntries(animals.map(([kind, name]) => [kind, name])),
};
// What a Trade Cart or Cog needs before it earns anything.
export const tradeSite = { TradeCart: 'Market', TradeCog: 'Dock' };
export const FARM_TIP = 'hold Shift over a Town Center or Mill to lay farms around it';
export const buildingNames = buildingKinds.map(kind => names[kind]);
export const techName = kind => kind === 'WarGalley' ? 'Medium Warships' : names[kind];

// All command codes precede wildlife and relics.
export const unitCodes = trainingKinds.length + 320 + 24;
export const buildingCodes = buildingKinds.length + 16;
export const wildlife = new Map(animals.map(([kind, , , role]) =>
  [kind, { herdable: role === "livestock", edible: role !== "predator" && role !== "ambient", predator: role === "predator" }]));
const nonProduction = [...wildlife.keys(), 'Relic'];

export const price = amounts => amounts.map((amount, index) =>
  amount ? amount + ' ' + ['food', 'wood', 'gold', 'stone'][index] : '').filter(Boolean).join(' · ');

// Actor metadata by command code for the civilisations in the match.
const native = [new Map(), new Map()];
const datClasses = new Map(classes.flatMap(([, label, codes]) => codes.map(code => [code, label])));
export const classOrder = [...new Set(classes.map(([, label]) => label))];
const defaultProfiles = new Map(units.map(row => [row[1], {
  label: datClasses.get(row[13]) ?? (row[1] === 'Abbot' ? 'Monks' : row[13] === null ? 'Officers' : 'Other'), period: row[9][0],
}]));
const profiles = new Map(defaultProfiles);
export const unitClass = kind => profiles.get(kind)?.label ?? 'Other';
export const unitPeriod = kind => (profiles.get(kind)?.period ?? 0) / 100;
const nativeKind = (group, code) => ['NativeUnit', 'NativeBuilding'][group] + code;
export const unitKind = code => trainingKinds[code] ?? nativeKind(0, code);
export const buildingKind = code => buildingKinds[code] ?? nativeKind(1, code);
export const actorKind = code => code < unitCodes ? unitKind(code)
  : code < unitCodes + buildingCodes ? buildingKind(code - unitCodes)
  : nonProduction[code - unitCodes - buildingCodes];
const commandCodes = (count, name) => new Map(Array.from({ length: count }, (_, code) => [name(code), code]));
const structures = commandCodes(buildingCodes, buildingKind);
const actors = commandCodes(unitCodes, unitKind);
export const buildingCode = kind => structures.get(kind);
export const isBuilding = kind => structures.has(kind);
export const isUnit = kind => actors.has(kind);
export const knownBuilding = code => names[buildingKind(code)] !== undefined;
export const buildingRule = (kind, rules) => rules[structures.get(kind)] ?? native[1].get(structures.get(kind));
export const unitCommandRules = (kind, unitRules) => unitRules[kind] ?? native[0].get(actors.get(kind));

/** Every technology code, built in or imported (Rust: Tech::CODE_COUNT). */
export const techCodes = 127;
let listedTechs = new Map();
export const techTitle = code => listedTechs.get(code)?.name ??
  (techKinds[code] ? techName(techKinds[code]) : 'Civilisation upgrade');
export const techArt = code => listedTechs.get(code)?.art ?? techIds[code] ?? -1;

/** The seat's technologies from the rows Rust sends, built in and imported alike:
 *  code, site, card cell, four costs, an imported one's name, art and effect, then seconds. */
export function listTechs(rows) {
  const techs = Array.from(rows, ([index, site, cell, food, wood, gold, stone, imported, art, effect, seconds, spiesService]) => {
    const kind = techKinds[index], name = kind ? techName(kind) : imported ?? 'Civilisation upgrade';
    const cost = [food, wood, gold, stone];
    return { index, site, cell, cost, name, art: art ?? techIds[index] ?? -1,
      effect: effect ?? undefined, seconds, spiesService,
      id: 'research-' + (kind ? id(kind) : id(name) + '-' + index),
      label: [name, price(cost)].filter(Boolean).join(' · ') };
  });
  listedTechs = new Map(techs.map(tech => [tech.index, tech]));
  return techs;
}

const defaultNames = { ...names }, defaultPortraits = { ...portraitIds };
const nativeCatalogListeners = new Set();
export function onNativeCatalog(listener) { nativeCatalogListeners.add(listener); }

export function installNative(rows) {
  for (const [group, entries] of native.entries()) {
    for (const code of entries.keys()) {
      const kind = group ? buildingKind(code) : unitKind(code);
      if (group === 0) {
        if (defaultProfiles.has(kind)) profiles.set(kind, defaultProfiles.get(kind));
        else profiles.delete(kind);
      }
      if (kind in defaultNames) names[kind] = defaultNames[kind]; else delete names[kind];
      if (kind in defaultPortraits) portraitIds[kind] = defaultPortraits[kind]; else delete portraitIds[kind];
    }
    entries.clear();
  }
  for (const [group, code, id, f, w, g, s, flag, name, formation, stance, eats, label, period] of rows) {
    const kind = group ? buildingKind(code) : unitKind(code);
    if (group === 0) profiles.set(kind, { label, period });
    names[kind] = name;
    portraitIds[kind] = id;
    native[group].set(code, { kind, id, cost: [f, w, g, s], flag: flag === 1, name, formation: formation === 1, stance: stance === 1, eats, label, period });
  }
  for (const listener of nativeCatalogListeners) listener();
}
