//! The class column of the unit table says of every built-in unit whether it is a soldier.
use super::*;
use UnitKind as U;

#[test]
fn every_built_in_unit_serves_in_its_arm_and_nobody_else_is_a_soldier() {
    let w = GameWorld::new(aoe_core::WorldConfig::new(32, 32, aoe_core::Seed(1)).unwrap()).unwrap();
    let foot = [
        U::Militia,
        U::ManAtArms,
        U::LongSwordsman,
        U::TwoHandedSwordsman,
        U::Champion,
        U::Spearman,
        U::Pikeman,
        U::Halberdier,
    ];
    let shooters = [
        U::Archer,
        U::Crossbowman,
        U::Arbalester,
        U::Skirmisher,
        U::EliteSkirmisher,
        U::HandCannoneer,
        U::CavalryArcher,
        U::HeavyCavalryArcher,
    ];
    for kind in U::ALL {
        let expected = match kind {
            k if foot.contains(&k) => Some(0),
            k if shooters.contains(&k) => Some(1),
            k if k.is_siege() => Some(3),
            U::Scout | U::LightCavalry | U::Hussar => Some(4),
            k if k.is_mounted() => Some(2),
            _ => None,
        };
        assert_eq!(w.soldier_role(PlayerId(0), kind), expected, "{kind:?}");
    }
}
