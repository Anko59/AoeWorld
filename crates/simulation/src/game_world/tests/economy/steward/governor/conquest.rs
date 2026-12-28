use super::*;
use aoe_core::WorldPosition;

#[test]
fn the_governors_town_passes_across_the_border_but_the_rest_of_the_province_stays() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let second = second_town_center(&mut w);
    let castle = castle_in_second_province(&mut w);
    let house = w
        .insert_building(
            P0,
            BuildingKind::House,
            TileRect::from_xywh(125, 90, 2, 2),
            true,
        )
        .unwrap();
    let governor = governor_at(&mut w, second);
    assert_eq!(w.province_rule(2), ProvinceRule::Governed(P0));
    let enemy = PlayerId(1);
    w.place_town_center(enemy, TileCoord::new(220, 210))
        .unwrap();
    let soldier = w
        .spawn_militia(
            enemy,
            WorldPosition::from_tile_center(TileCoord::new(149, 90)).unwrap(),
        )
        .unwrap();
    let mut changes = Vec::new();
    let hp = w.building(second).unwrap().max_hp;
    w.resolve_hit(
        (soldier, enemy),
        second,
        hp * 3 / 4,
        0,
        crate::DamageKind::Melee,
        &mut changes,
    );
    w.advance_surrender(&mut changes);
    assert_eq!(w.building(second).unwrap().player, P0);
    w.resolve_hit(
        (soldier, enemy),
        second,
        hp,
        0,
        crate::DamageKind::Melee,
        &mut changes,
    );
    w.advance_surrender(&mut changes);
    assert_eq!(w.province_rule(2), ProvinceRule::Ungoverned);
    assert_eq!(w.unit(governor).unwrap().hp, 0);
    assert!(w.office_held_by(OfficeRank::Governor, governor).is_none());
    assert_eq!(w.building(second).unwrap().player, enemy);
    assert_eq!(
        w.building(house).unwrap().player,
        enemy,
        "the province line is no wall"
    );
    assert_eq!(w.building(castle).unwrap().player, P0);
    assert_eq!(w.building(first).unwrap().player, P0);
    assert!(!w.defeated(P0));
}
