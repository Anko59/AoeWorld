use crate::{UnitCombat, UnitKind};

/// Weapon geometry in hundredths of a tile.
pub(super) struct NavalDamage {
    pub(super) range_hundredths: u16,
    pub(super) contact_hundredths: u16,
    pub(super) blast_hundredths: u16,
}

const fn damage(range: u16, contact: u16, blast: u16) -> NavalDamage {
    NavalDamage {
        range_hundredths: range,
        contact_hundredths: contact,
        blast_hundredths: blast,
    }
}

// Combat classes belong to combat/classes; these are weapon geometry only.
// Demolition blast radii are the DAT BlastWidth (2.5 / 3 / 3.25 tiles).
const NONE: NavalDamage = damage(0, 0, 0);
pub(super) fn damage_stats(kind: UnitKind) -> Option<&'static NavalDamage> {
    const GALLEY: NavalDamage = damage(500, 0, 0);
    const WAR_GALLEY: NavalDamage = damage(600, 0, 0);
    const GALLEON: NavalDamage = damage(700, 0, 0);
    const FIRE: NavalDamage = damage(250, 0, 0);
    const RAFT: NavalDamage = damage(0, 100, 250);
    const DEMOLITION: NavalDamage = damage(0, 100, 300);
    const HEAVY: NavalDamage = damage(0, 100, 325);
    const HULK: NavalDamage = damage(0, 100, 0);
    const CANNON: NavalDamage = damage(1300, 0, 0);
    const ELITE: NavalDamage = damage(1500, 0, 0);
    const CATAPULT: NavalDamage = damage(1200, 0, 0);
    Some(match kind {
        UnitKind::Galley => &GALLEY,
        UnitKind::WarGalley => &WAR_GALLEY,
        UnitKind::Galleon => &GALLEON,
        UnitKind::FireGalley | UnitKind::FireShip | UnitKind::FastFireShip => &FIRE,
        UnitKind::DemolitionRaft => &RAFT,
        UnitKind::DemolitionShip => &DEMOLITION,
        UnitKind::HeavyDemolitionShip => &HEAVY,
        UnitKind::Hulk | UnitKind::WarHulk | UnitKind::Carrack => &HULK,
        UnitKind::CannonGalleon => &CANNON,
        UnitKind::EliteCannonGalleon => &ELITE,
        UnitKind::CatapultGalleon => &CATAPULT,
        UnitKind::TransportShip => &NONE,
        _ => return None,
    })
}

pub(in crate::game_world) fn attack_range(stats: &UnitCombat) -> i64 {
    let hundredths = damage_stats(stats.kind).map_or(u16::from(stats.range) * 100, |naval| {
        naval.range_hundredths
            + naval.contact_hundredths
            + u16::from(
                stats
                    .range
                    .saturating_sub(crate::unit_combat(stats.kind).range),
            ) * 100
    });
    i64::from(hundredths) * i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE) / 100
}
