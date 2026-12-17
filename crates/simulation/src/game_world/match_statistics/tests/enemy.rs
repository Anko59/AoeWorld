//! An enemy's record is readable only while the viewer can see the entity.
use super::*;
use aoe_core::WorldPosition;

#[test]
fn enemy_record_is_read_only_while_the_viewer_sees_the_entity() {
    let own = PlayerId(0);
    let enemy = PlayerId(1);
    let mut w = GameWorld::new(Default::default()).unwrap();
    // A position on the default map that the existing record tests also use.
    let far = WorldPosition::new(560, 560);
    let attacker = w.spawn_kind(enemy, UnitKind::Militia, far).unwrap();

    // Fog off while the enemy takes a kill, so the kill is observed.
    w.set_fog_disabled(true);
    let victim = w.spawn_kind(own, UnitKind::Villager, far).unwrap();
    w.resolve_hit(
        (attacker, enemy),
        victim,
        10_000,
        0,
        crate::DamageKind::Melee,
        &mut vec![],
    );
    w.advance();

    // Fog on, and the viewer has no unit near the attacker: it is hidden.
    w.set_fog_disabled(false);
    w.advance();
    assert!(!w.unit_visible_to(own, attacker));
    assert!(!w.entity_record_visible(own, attacker));
    assert!(w.selected_combat_records(own, &[attacker]).is_empty());

    // A unit of the viewer that reaches the attacker's sight reveals it.
    let _scout = w.spawn_kind(own, UnitKind::Villager, far).unwrap();
    w.advance();
    assert!(w.unit_visible_to(own, attacker));
    assert!(w.entity_record_visible(own, attacker));
    let rows = w.selected_combat_records(own, &[attacker]);
    assert_eq!(
        rows.iter()
            .map(|r| (r.kind.as_str(), r.kills))
            .collect::<Vec<_>>(),
        [("Militia", 1)]
    );
}

#[test]
fn visible_enemy_house_has_zero_kills_and_razes() {
    let viewer = PlayerId(0);
    let mut w = GameWorld::new(Default::default()).unwrap();
    let house = w
        .insert_building(
            PlayerId(1),
            crate::BuildingKind::House,
            aoe_core::TileRect::from_xywh(8, 8, 2, 2),
            true,
        )
        .unwrap();
    assert!(w.selected_combat_records(viewer, &[house]).is_empty());
    w.set_fog_disabled(true);
    let rows = w.selected_combat_records(viewer, &[house]);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].kills, rows[0].razes), (0, 0));
}
