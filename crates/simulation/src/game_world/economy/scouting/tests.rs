use crate::{EconomyError, GameWorld, TileVisibility, UnitKind};
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};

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
fn combat_and_death_cancel_auto_scout_and_release_its_job() {
    let (mut w, id) = world();
    let enemy = w.spawn_unit(PlayerId(1), at(64, 63)).unwrap();
    w.issue_auto_scout(PlayerId(0), id, true).unwrap();
    w.issue_attack(PlayerId(0), id, enemy).unwrap();
    assert!(!w.unit(id).unwrap().auto_scout);
    w.issue_auto_scout(PlayerId(0), id, true).unwrap();
    let index = w.lookup[&id];
    w.kill_unit(index);
    assert!(!w.unit(id).unwrap().auto_scout);
    assert!(!w.economy.scouts.contains_key(&id));
    assert!(!w.economy.scout_searches.contains(&id));
    assert!(w.issue_auto_scout(PlayerId(0), id, true).is_err());
}

#[test]
fn a_fully_explored_world_does_not_restart_hopeless_scout_routes() {
    let (mut w, id) = world();
    w.set_fog_disabled(true);
    w.issue_auto_scout(PlayerId(0), id, true).unwrap();
    for _ in 0..100 {
        w.advance();
    }
    assert_eq!(w.unit(id).unwrap().position, at(64, 64));
    assert!(w.movement_order(id).is_none());
    w.issue_auto_scout(PlayerId(0), id, false).unwrap();
    assert!(!w.unit(id).unwrap().auto_scout);
}

#[test]
fn scout_crosses_a_large_explored_square_to_reach_its_frontier() {
    let mut w = GameWorld::new(WorldConfig::new(1024, 1024, Seed(7)).unwrap()).unwrap();
    let id = w.spawn_unit(PlayerId(0), at(512, 512)).unwrap();
    let observer = w.allocate_entity_id().unwrap();
    for y in 256..768 {
        for x in 256..768 {
            w.update_observer(observer, Some((PlayerId(0), TileCoord::new(x, y), 0)));
        }
    }
    w.update_observer(observer, None);
    assert_eq!(
        w.visibility(PlayerId(0), TileCoord::new(512, 512)),
        TileVisibility::Visible
    );
    let revision = w.player_vision_revision(PlayerId(0));
    w.issue_auto_scout(PlayerId(0), id, true).unwrap();
    let mut peak_pending = 0;
    let mut peak_settled_chunks = 0;
    for _ in 0..5000 {
        w.advance();
        if let Some(search) = w
            .economy
            .scouts
            .get(&id)
            .and_then(|job| job.search.as_ref())
        {
            peak_pending = peak_pending.max(search.costs.len());
            peak_settled_chunks = peak_settled_chunks.max(search.settled.len());
        }
        if w.movement_order(id).is_some() {
            break;
        }
    }
    assert_eq!(w.player_vision_revision(PlayerId(0)), revision);
    let target = w
        .movement_order(id)
        .expect("search must reach beyond 65,536 explored tiles")
        .target_tile;
    assert!((target.x - 512).abs().max((target.y - 512).abs()) > 140);
    assert!(super::NEIGHBOURS[..4].iter().any(|(dx, dy)| {
        w.visibility(PlayerId(0), TileCoord::new(target.x + dx, target.y + dy))
            == TileVisibility::Unexplored
    }));
    assert!(w.unit(id).unwrap().auto_scout);
    assert!(peak_pending < 4096, "pending distances: {peak_pending}");
    assert!(
        peak_settled_chunks <= 256,
        "settled chunks: {peak_settled_chunks}"
    );
    eprintln!(
        "512-square search: {peak_pending} pending distances, {peak_settled_chunks} settled chunk bitsets"
    );
}

#[test]
fn auto_scout_keeps_its_target_until_arrival_despite_new_vision() {
    let (mut w, id) = world();
    w.issue_auto_scout(PlayerId(0), id, true).unwrap();
    for _ in 0..32 {
        w.advance();
        if w.movement_order(id).is_some() {
            break;
        }
    }
    let goal = w.movement_order(id).expect("first frontier").destination;
    let requests = w.order_demand()[crate::OrderIssuer::AutoScout as usize].route_requests;
    for _ in 0..400 {
        w.advance();
        if w.movement_order(id).is_some_and(|o| o.destination != goal) {
            assert_eq!(
                w.unit(id).unwrap().position,
                goal,
                "finish the old frontier first"
            );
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
fn equally_near_frontiers_are_chosen_in_all_four_directions() {
    let origin = TileCoord::new(64, 64);
    let mut sectors = [0; 4];
    for seed in 0..96 {
        let config = WorldConfig::new(128, 128, Seed(seed)).unwrap();
        let mut world = GameWorld::new(config).unwrap();
        let scout = world
            .spawn_unit(PlayerId(0), at(origin.x, origin.y))
            .unwrap();
        world.issue_auto_scout(PlayerId(0), scout, true).unwrap();
        for _ in 0..16 {
            world.advance();
            if world.movement_order(scout).is_some() {
                break;
            }
        }
        let goal = world.movement_order(scout).unwrap().target_tile;
        let (x, y) = (goal.x - origin.x, goal.y - origin.y);
        let direction = if x.abs() >= y.abs() {
            usize::from(x < 0)
        } else {
            2 + usize::from(y < 0)
        };
        sectors[direction] += 1;
    }
    assert!(
        sectors.iter().all(|count| (12..=36).contains(count)),
        "{sectors:?}"
    );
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
