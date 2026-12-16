use super::*;

#[test]
fn castellan_skips_automatic_repairs_across_the_border() {
    let (mut w, holder, _) = province_works();
    let player = PlayerId(0);
    w.issue_vassal_settings(player, holder, crate::VassalSettings::new(0, 0, 50))
        .unwrap();
    let wall = w
        .insert_building(
            player,
            BuildingKind::StoneWall,
            TileRect::from_xywh(106, 90, 1, 1),
            true,
        )
        .unwrap();
    let enemy = PlayerId(1);
    let raider = w
        .spawn_kind(enemy, UnitKind::Militia, from_tile(105, 90))
        .unwrap();
    w.resolve_hit(
        (raider, enemy),
        wall,
        37,
        0,
        DamageKind::Melee,
        &mut Vec::new(),
    );
    advance(&mut w, 35);
    assert!(
        w.office(OfficeId::new(wall, OfficeRank::MasterBuilder))
            .is_none()
    );
}
