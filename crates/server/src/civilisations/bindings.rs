//! Bind the current fixed gameplay identities to Genie slots.
use aoe_simulation::{BuildingKind as B, Tech as T, UnitKind as U};

pub(super) const UNITS: &[(U, u16)] = aoe_core::unit_roster!(bindings U);

// The operating Town Center supplies its combat stats and research location.
// The separate construction object supplies the price and build time.
pub(super) const TOWN_CENTER_CONSTRUCTION: u16 = 621;

// The DAT has one record an age for these; the game keeps one building.
pub(super) const TOWN_CENTER: u16 = 109;
pub(super) const TOWN_CENTER_AGES: [u16; 3] = [71, 141, 142];
pub(super) const DOCK: u16 = 45;
pub(super) const DOCK_AGES: [u16; 3] = [133, 47, 51];

/// Antiquity's own records for the transport and the merchant ship.
pub(super) const UNIT_ALTERNATES: [(U, u16); 2] = [(U::TransportShip, 2148), (U::TradeCog, 2149)];

pub(super) fn unit_stats_id(kind: U, id: u16) -> u16 {
    aoe_core::unit_roster!(stats U kind id)
}

pub(super) const BUILDINGS: &[(B, u16)] = aoe_core::unit_roster!(buildings B);

pub(super) const TECHS: &[(T, u16)] = &[
    (T::Loom, 22),
    (T::TownWatch, 8),
    (T::FeudalAge, 101),
    (T::DoubleBitAxe, 202),
    (T::HorseCollar, 14),
    (T::GoldMining, 55),
    (T::StoneMining, 278),
    (T::Wheelbarrow, 213),
    (T::ManAtArms, 222),
    (T::Forging, 67),
    (T::ScaleMailArmor, 74),
    (T::ScaleBardingArmor, 81),
    (T::Fletching, 199),
    (T::PaddedArcherArmor, 211),
    (T::CastleAge, 102),
    (T::LongSwordsman, 207),
    (T::Pikeman, 197),
    (T::Crossbowman, 100),
    (T::EliteSkirmisher, 98),
    (T::LightCavalry, 254),
    (T::HandCart, 249),
    (T::TownPatrol, 280),
    (T::IronCasting, 68),
    (T::ChainMailArmor, 76),
    (T::ChainBardingArmor, 82),
    (T::BodkinArrow, 200),
    (T::LeatherArcherArmor, 212),
    (T::HeavyPlow, 13),
    (T::BowSaw, 203),
    (T::GoldShaftMining, 182),
    (T::Masonry, 50),
    (T::Ballistics, 93),
    (T::MurderHoles, 322),
    (T::WarGalley, 34),
    (T::ImperialAge, 103),
    (T::TwoHandedSwordsman, 217),
    (T::Champion, 264),
    (T::Halberdier, 429),
    (T::Arbalester, 237),
    (T::Cavalier, 209),
    (T::Paladin, 265),
    (T::Hussar, 428),
    (T::CappedRam, 96),
    (T::SiegeRam, 255),
    (T::Onager, 257),
    (T::BlastFurnace, 75),
    (T::PlateMailArmor, 77),
    (T::PlateBardingArmor, 80),
    (T::Bracer, 201),
    (T::RingArcherArmor, 219),
    (T::CropRotation, 12),
    (T::TwoManSaw, 221),
    (T::StoneShaftMining, 279),
    (T::Squires, 215),
    (T::Arson, 602),
    (T::Gambesons, 875),
    (T::ThumbRing, 437),
    (T::ParthianTactics, 436),
    (T::Bloodlines, 435),
    (T::Husbandry, 39),
    (T::Architecture, 51),
    (T::SiegeEngineers, 377),
    (T::HeatedShot, 380),
    (T::Arrowslits, 608),
    (T::FortifiedWall, 194),
    (T::GuardTower, 140),
    (T::Keep, 63),
    (T::Devotion, 46),
    (T::Faith, 45),
    (T::Fervor, 252),
    (T::Sanctity, 231),
    (T::HerbalMedicine, 441),
    (T::Theocracy, 438),
    (T::Illumination, 233),
    (T::BlockPrinting, 230),
    (T::Atonement, 319),
    (T::Redemption, 316),
    (T::Heresy, 439),
    (T::Conscription, 315),
    (T::Hoardings, 379),
    (T::Sappers, 321),
    (T::Spies, 408),
    (T::Caravan, 48),
    (T::Guilds, 15),
    (T::Banking, 17),
    (T::Coinage, 23),
    (T::TreadmillCrane, 54),
    (T::FishingLines, 906),
    (T::Gillnets, 65),
    (T::Careening, 374),
    (T::DryDock, 375),
    (T::Shipwright, 373),
    (T::ClinkerConstruction, 908),
    (T::CarvelHull, 907),
    (T::Siphons, 909),
    (T::Incendiaries, 910),
    (T::HeavyWarships, 35),
    (T::DemolitionShip, 905),
    (T::HeavyDemolitionShip, 244),
    (T::EliteCannonGalleon, 376),
    (T::Chemistry, 47),
    (T::HeavyCavalryArcher, 218),
    (T::HeavyCamelRider, 236),
    (T::HeavyScorpion, 239),
    (T::SiegeOnager, 320),
];
