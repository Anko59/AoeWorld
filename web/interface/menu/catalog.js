import units from './units.js';
import managerIcons from './manager-icons.js';
// The metadata follows protocol order. Rules and eligibility arrive from the game.
const words = text => text.trim().split(/\s+/);
export const trainingKinds = units.map(([, kind]) => kind);
export const buildingKinds = words(`
  TownCenter House LumberCamp MiningCamp Mill Farm Barracks PalisadeWall Outpost
  Dock ArcheryRange Stable Blacksmith Market WatchTower PalisadeGate Castle
  Monastery University SiegeWorkshop Bridge StoneWall StoneGate Road Wonder FishTrap
  GuardTower Keep
`);
// Upgraded towers have selection cards but no foundation commands.
export const buildableKinds = buildingKinds.filter(kind => kind !== 'GuardTower' && kind !== 'Keep');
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
  TownCenter: 109,
  House: 70,
  LumberCamp: 562,
  MiningCamp: 584,
  Mill: 68,
  Farm: 50,
  Barracks: 12,
  PalisadeWall: 72,
  Outpost: 598,
  Dock: 45,
  ArcheryRange: 87,
  Stable: 101,
  Blacksmith: 103,
  Market: 84,
  WatchTower: 79,
  GuardTower: 234,
  Keep: 235,
  FishTrap: 199,
  PalisadeGate: 792,
  StoneWall: 117,
  StoneGate: 487,
  Sheep: 594,
  Deer: 65,
  Boar: 48,
  Wolf: 126,
  Castle: 82,
  Monastery: 104,
  University: 209,
  SiegeWorkshop: 49,
  Wonder: 276,
};
export const techIds = [22,8,101,202,14,55,278,213,222,67,74,81,199,211,102,207,197,100,98,254,249,280,68,76,82,200,212,13,203,182,50,93,322,34,103,217,264,429,237,209,265,428,96,255,257,75,77,80,201,219,12,221,279,215,602,875,437,436,435,39,51,377,380,608,194,140,63,46,45,252,231,441,438,233,230,319,316,439,315,379,321,408,48,15,17,23,54,906,65,374,375,373,908,907,909,910,35,905,244,376,47,218,236,239,320];

const readable = kind => kind.replace(/([a-z])([A-Z])/g, '$1 $2');
export const id = kind => readable(kind).toLowerCase().replaceAll(' ', '-');
export const names = {
  ...Object.fromEntries([...buildingKinds, ...techKinds].map(kind => [kind, readable(kind)])),
  ...Object.fromEntries(units.map(([, kind, name]) => [kind, name])),
  Spies: 'Spies/Treason', DoubleBitAxe: 'Double-Bit Axe',
  Wonder: 'Palace',
  Sheep: 'Sheep', Deer: 'Deer', Boar: 'Boar', Wolf: 'Wolf',
};
export const FARM_TIP = 'hold Shift over a Town Center or Mill to lay farms around it';
export const buildingNames = buildingKinds.map(kind => names[kind]);
export const techName = kind => kind === 'WarGalley' ? 'Medium Warships' : names[kind];

// The native HUD sends protocol unit kinds, then buildings and wildlife.
export const actorKinds = [...trainingKinds, ...buildingKinds, 'Sheep', 'Deer', 'Boar', 'Wolf', 'Relic'];

export const price = amounts => amounts.map((amount, index) =>
  amount ? amount + ' ' + ['food', 'wood', 'gold', 'stone'][index] : '').filter(Boolean).join(' · ');

// Imported units and buildings by code. Technologies are in the one list below.
const native = [new Map(), new Map()];
const nativeKind = (group, code) => ['NativeUnit', 'NativeBuilding'][group] + code;
export const unitKind = code => trainingKinds[code] ?? nativeKind(0, code);
export const buildingKind = code => buildingKinds[code] ?? nativeKind(1, code);
export const actorKind = code => code >= 1280 ? buildingKind(code - 1280) :
  code >= 1024 ? unitKind(code - 1024) : actorKinds[code];
export const isBuilding = kind => buildingKinds.includes(kind) || kind?.startsWith('NativeBuilding');
export const isUnit = kind => trainingKinds.includes(kind) || kind?.startsWith('NativeUnit');
// Command rules for any unit: the game derives them from its combat data.
export const unitCommandRules = (kind, unitRules) => unitRules[kind] ??
  (kind?.startsWith('NativeUnit') ? native[0].get(Number(kind.slice(10))) : undefined);
export const nativeEntry = (group, code) => native[group].get(code);

/** Every technology code, built in or imported (Rust: Tech::CODE_COUNT). */
export const techCodes = 127;
let listedTechs = new Map();
export const techTitle = code => listedTechs.get(code)?.name ??
  (techKinds[code] ? techName(techKinds[code]) : 'Civilisation upgrade');
export const techArt = code => listedTechs.get(code)?.art ?? techIds[code] ?? -1;

/** The seat's technologies from the rows Rust sends, built in and imported alike:
 *  code, site, card cell, four costs, then an imported one's name and art. */
export function listTechs(rows) {
  const techs = Array.from(rows, ([index, site, cell, food, wood, gold, stone, imported, art]) => {
    const kind = techKinds[index], name = kind ? techName(kind) : imported ?? 'Civilisation upgrade';
    const cost = [food, wood, gold, stone];
    return { index, site, cell, cost, name, art: art ?? techIds[index] ?? -1,
      id: 'research-' + (kind ? id(kind) : id(name) + '-' + index),
      label: [name, price(cost)].filter(Boolean).join(' · ') };
  });
  listedTechs = new Map(techs.map(tech => [tech.index, tech]));
  return techs;
}

const nativeCatalogListeners = new Set();
export function onNativeCatalog(listener) { nativeCatalogListeners.add(listener); }

export function installNative(rows) {
  for (const [group, entries] of native.entries()) {
    for (const code of entries.keys()) {
      const kind = nativeKind(group, code);
      delete names[kind];
      delete portraitIds[kind];
    }
    entries.clear();
  }
  for (const [group, code, id, f, w, g, s, flag, name, formation, stance, eats] of rows) {
    const kind = nativeKind(group, code);
    names[kind] = name;
    portraitIds[kind] = id;
    native[group].set(code, { kind, id, cost: [f, w, g, s], flag: flag === 1, name, formation: formation === 1, stance: stance === 1, eats });
  }
  for (const listener of nativeCatalogListeners) listener();
}

export function updateNativePrices(rows) {
  for (let i = 0; i < rows.length; i += 6) {
    const entry = native[rows[i]]?.get(rows[i + 1]);
    if (entry) entry.cost = [rows[i + 2], rows[i + 3], rows[i + 4], rows[i + 5]];
  }
}
