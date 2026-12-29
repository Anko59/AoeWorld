use crate::{EconomyError, GameWorld, UnitKind};
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};

mod shared;
mod stops;

fn world() -> (GameWorld, aoe_core::EntityId) {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let id = w.spawn_unit(PlayerId(0), at(64, 64)).unwrap();
    (w, id)
}
fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn auto_scout_rejects_foreign_and_unmounted_units_and_manual_orders_cancel_it() {
    let (mut w, id) = world();
    let worker = w.spawn_villager(PlayerId(0), at(62, 62)).unwrap();
    assert_eq!(
        w.issue_auto_scout(PlayerId(1), id, true),
        Err(EconomyError::NotOwner)
    );
    assert_eq!(
        w.issue_auto_scout(PlayerId(0), worker, true),
        Err(EconomyError::WrongUnitKind)
    );
    assert_eq!(w.unit(id).unwrap().kind, UnitKind::Scout);
    w.issue_auto_scout(PlayerId(0), id, true).unwrap();
    w.issue_move(id, at(60, 60)).unwrap();
    assert!(!w.unit(id).unwrap().auto_scout);
    let order = w.movement_order(id);
    w.issue_auto_scout(PlayerId(0), id, false).unwrap();
    assert_eq!(
        w.movement_order(id),
        order,
        "an already-off toggle preserves manual movement"
    );
    w.issue_auto_scout(PlayerId(0), id, true).unwrap();
    w.issue_stop(PlayerId(0), id).unwrap();
    assert!(!w.unit(id).unwrap().auto_scout);
    assert!(w.movement_order(id).is_none());
}

#[test]
fn auto_scout_chooses_its_next_goal_just_before_it_arrives() {
    let (mut w, id) = world();
    w.issue_auto_scout(PlayerId(0), id, true).unwrap();
    let goal = stops::next_goal(&mut w, id);
    let requests = w.order_demand()[crate::OrderIssuer::AutoScout as usize].route_requests;
    for _ in 0..400 {
        w.advance();
        let order = w.movement_order(id).expect("it never stops");
        if order.target_tile != goal {
            let left = super::near(w.unit(id).unwrap().position.tile_floor(), goal);
            assert!(left <= super::ARRIVED_TILES, "{left} tiles before its goal");
            return;
        }
        assert_eq!(
            w.order_demand()[crate::OrderIssuer::AutoScout as usize].route_requests,
            requests
        );
    }
    panic!("scout never completed its first frontier");
}

#[test]
fn auto_scout_accepts_imported_cavalry_by_dat_class_and_refuses_imported_infantry() {
    use crate::civilisation::{CivilisationRules, ImportedUnit};
    let player = PlayerId(0);
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let mut rules = CivilisationRules::new(7);
    // DE unit classes: 12 is the mounted melee and camel class, 6 is infantry.
    for (slot, unit_class, name) in [
        (0, 12, "Steppe Lancer"),
        (1, 12, "Camel Scout"),
        (2, 6, "Pikeman"),
    ] {
        let kind = UnitKind::from_imported_land(slot).unwrap();
        let mut combat = *crate::unit_combat(UnitKind::Archer);
        combat.kind = kind;
        rules.add_imported_unit(ImportedUnit {
            native_id: 3000 + slot as u16,
            name: name.into(),
            age: crate::Age::Castle,
            combat,
            training_sites: vec![],
            required: None,
            counted_prerequisites: None,
            projectile: None,
            windup_millis: None,
            range_hundredths: [0, 100],
            death_millis: None,
            stat_effects: vec![],
            unit_class,
        });
    }
    w.set_civilisation_rules(player, rules).unwrap();
    let lancer = w
        .spawn_kind(player, UnitKind::from_imported_land(0).unwrap(), at(64, 64))
        .unwrap();
    let camel = w
        .spawn_kind(player, UnitKind::from_imported_land(1).unwrap(), at(66, 64))
        .unwrap();
    let pikeman = w
        .spawn_kind(player, UnitKind::from_imported_land(2).unwrap(), at(68, 64))
        .unwrap();
    let archer = w.spawn_kind(player, UnitKind::Archer, at(70, 64)).unwrap();
    assert_eq!(w.issue_auto_scout(player, lancer, true), Ok(()));
    assert_eq!(w.issue_auto_scout(player, camel, true), Ok(()));
    assert_eq!(
        w.issue_auto_scout(player, pikeman, true),
        Err(EconomyError::WrongUnitKind)
    );
    assert_eq!(
        w.issue_auto_scout(player, archer, true),
        Err(EconomyError::WrongUnitKind)
    );
    assert!(w.unit(lancer).unwrap().auto_scout);
    assert!(w.unit(camel).unwrap().auto_scout);
}
