//! Unit effects: speed, hit points, armour, fire rate and attack bonuses.
use super::*;

#[test]
fn siege_engineers_add_range_to_artillery_and_a_fifth_to_its_building_bonus() {
    let (mut w, _) = castle_player();
    let mangonel = w
        .spawn_kind(PlayerId(0), UnitKind::Mangonel, tile(90, 90))
        .unwrap();
    let range = w.unit_stats(mangonel).unwrap().range;
    learn(&mut w, Tech::SiegeEngineers);
    assert_eq!(w.unit_stats(mangonel).unwrap().range, range + 1);
    let enemy = w
        .insert_building(
            PlayerId(1),
            BuildingKind::Barracks,
            aoe_core::TileRect::from_xywh(100, 100, 3, 3),
            true,
        )
        .unwrap();
    assert_eq!(
        w.tech_attack_bonus(UnitKind::Mangonel, PlayerId(0), enemy, 100),
        20
    );
    assert_eq!(
        w.tech_attack_bonus(UnitKind::Archer, PlayerId(0), enemy, 100),
        0
    );
}

#[test]
fn arson_and_sappers_add_attack_against_buildings_and_rams() {
    let (mut w, _) = castle_player();
    let enemy = w
        .insert_building(
            PlayerId(1),
            BuildingKind::Barracks,
            aoe_core::TileRect::from_xywh(100, 100, 3, 3),
            true,
        )
        .unwrap();
    let ram = w
        .spawn_kind(PlayerId(1), UnitKind::BatteringRam, tile(110, 110))
        .unwrap();
    let bonus = |w: &GameWorld, kind, target| w.tech_attack_bonus(kind, PlayerId(0), target, 0);
    assert_eq!(bonus(&w, UnitKind::Militia, enemy), 0);
    learn(&mut w, Tech::Arson);
    assert_eq!(bonus(&w, UnitKind::Militia, enemy), 2);
    assert_eq!(bonus(&w, UnitKind::Archer, enemy), 0);
    learn(&mut w, Tech::Sappers);
    assert_eq!(bonus(&w, UnitKind::Villager, enemy), 15);
    assert_eq!(bonus(&w, UnitKind::Villager, ram), 3);
}
