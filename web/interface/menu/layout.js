// Cell keys in the ordinary AoeWorld frame. See docs/ui/de-command-card.md.
export const gridKeys = 'QWERTASDFGZXCVB';

export const buildSlots = {
  economy: { House: 'Q', Mill: 'W', MiningCamp: 'E', LumberCamp: 'R', Dock: 'T',
    Farm: 'A', Blacksmith: 'S', Market: 'D', Monastery: 'F', University: 'G',
    TownCenter: 'Z', Wonder: 'X', Bridge: 'C' },
  military: { Barracks: 'Q', ArcheryRange: 'W', Stable: 'E', SiegeWorkshop: 'R',
    Road: 'T', Outpost: 'A', PalisadeWall: 'S', StoneWall: 'D', WatchTower: 'F',
    StoneGate: 'Z', PalisadeGate: 'X', Castle: 'C' },
};

// A row maps one cell to every replacement in a unit or technology line.
// The catalog still owns each command's site, availability, cost and effects.
function cells(lines) {
  return Object.fromEntries(Object.entries(lines).flatMap(([cell, line]) =>
    line.split(' ').map(kind => [kind, cell])));
}

export const trainingCells = cells({
  Q: 'Villager Militia ManAtArms LongSwordsman TwoHandedSwordsman Champion Archer Crossbowman Arbalester Scout LightCavalry Hussar BatteringRam CappedRam SiegeRam Vassal Monk TradeCart FishingShip Chancellor',
  W: 'Steward Spearman Pikeman Halberdier Skirmisher EliteSkirmisher Knight Cavalier Paladin Mangonel Onager SiegeOnager Trebuchet TransportShip Marshal',
  E: 'CavalryArcher HeavyCavalryArcher CamelRider HeavyCamelRider Scorpion HeavyScorpion Petard Spy TradeCog Admiral',
  R: 'HandCannoneer BombardCannon General Galley WarGalley Galleon Spymaster',
  T: 'Engineer Hulk WarHulk Carrack Governor Abbot Ranger Captain Merchant Pioneer HighChaplain',
  S: 'FireGalley FireShip FastFireShip',
  D: 'DemolitionRaft DemolitionShip HeavyDemolitionShip',
  G: 'CannonGalleon EliteCannonGalleon',
  X: 'CatapultGalleon',
  A: 'MasterOfCoin',
});

export const researchCells = cells({
  Q: 'DoubleBitAxe BowSaw TwoManSaw HorseCollar HeavyPlow CropRotation GoldMining GoldShaftMining Forging IronCasting BlastFurnace Masonry Architecture',
  W: 'StoneMining StoneShaftMining ScaleMailArmor ChainMailArmor PlateMailArmor Caravan Redemption TreadmillCrane',
  E: 'ScaleBardingArmor ChainBardingArmor PlateBardingArmor Coinage Banking Atonement HeatedShot',
  R: 'Guilds Fervor Ballistics',
  T: 'Chemistry Devotion',
  A: 'Loom ManAtArms LongSwordsman TwoHandedSwordsman Champion Crossbowman Arbalester LightCavalry Hussar CappedRam SiegeRam Fletching BodkinArrow Bracer Sanctity SiegeEngineers DemolitionShip HeavyDemolitionShip',
  S: 'Wheelbarrow HandCart Pikeman Halberdier EliteSkirmisher Cavalier Paladin Onager SiegeOnager PaddedArcherArmor LeatherArcherArmor RingArcherArmor Faith MurderHoles',
  D: 'TownWatch TownPatrol HeavyCavalryArcher HeavyCamelRider HeavyScorpion Illumination FortifiedWall',
  F: 'Conscription BlockPrinting GuardTower Keep WarGalley HeavyWarships',
  G: 'Arrowslits',
  Z: 'FeudalAge CastleAge ImperialAge ThumbRing Bloodlines Hoardings Heresy FishingLines Gillnets',
  X: 'Squires Husbandry Sappers Theocracy',
  C: 'Arson ParthianTactics HerbalMedicine',
  V: 'Gambesons Spies EliteCannonGalleon',
  '1Q': 'Careening DryDock',
  '1W': 'ClinkerConstruction CarvelHull',
  '1E': 'Siphons Incendiaries',
  '1R': 'Shipwright',
});
