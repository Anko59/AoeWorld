use super::super::far_orders::{center, wide_world};
use aoe_core::PlayerId;

#[test]
fn owner_load_charges_the_requester_and_both_sides_of_a_fight() {
    let mut world = wide_world();
    let (a, b) = (PlayerId(0), PlayerId(1));
    let mover = world.spawn_villager(b, center(40, 30)).unwrap();
    assert!(world.issue_move(mover, center(400, 30)).unwrap());
    for _ in 0..60 {
        world.advance();
        if world.route_metrics.lookahead_work > 0 {
            break;
        }
    }
    let routes = &world.route_metrics;
    assert!(routes.searches_started > 0 && routes.lookahead_work > 0);
    let work = routes.issue_work + routes.fair_work + routes.lookahead_work;
    let idle = world.owner_load(a);
    assert_eq!((idle.route_searches, idle.route_work), (0, 0));
    let active = world.owner_load(b);
    assert_eq!(active.route_searches, routes.searches_started);
    assert_eq!(active.route_work, work);

    let attacker = world.spawn_unit(a, center(80, 80)).unwrap();
    let target = world.spawn_villager(b, center(81, 80)).unwrap();
    for attack in [1, 1000] {
        world.resolve_hit(
            (attacker, a),
            target,
            attack,
            0,
            crate::DamageKind::Melee,
            &mut Vec::new(),
        );
    }
    let source = world.owner_load(a);
    let victim = world.owner_load(b);
    assert_eq!((source.hits, victim.hits), (2, 0));
    assert_eq!(
        source.hits + victim.hits,
        u64::from(world.combat_stats().hits)
    );
    assert_eq!((source.hits_taken, victim.hits_taken), (0, 2));
    assert_eq!((source.kills, victim.kills), (1, 0));
    assert_eq!((source.losses, victim.losses), (0, 1));
    let at = Some(aoe_core::TileCoord::new(81, 80));
    let traded = world.battle_statistics(b, &[], at)[0].own.lost;
    assert!(traded > 0);
    assert_eq!(source.value_destroyed + victim.value_destroyed, traded);
    assert_eq!(source.value_lost + victim.value_lost, traded);
    assert_eq!(victim.value_lost, source.value_destroyed);
    assert_eq!((source.value_lost, victim.value_destroyed), (0, 0));
}

#[test]
fn owner_load_counts_resumed_work_once_above_the_default_seat_limit() {
    use super::fairness::{beside_ring, sealed_ring_world, tile_position};

    let mut world = sealed_ring_world(512, 250, 250);
    let player = PlayerId(199);
    let unit = world.spawn_unit(player, beside_ring(250, 250, 0)).unwrap();
    assert!(world.issue_move(unit, tile_position(250, 250)).unwrap());
    for _ in 0..3 {
        world.advance();
    }
    let metrics = &world.route_metrics;
    assert!(metrics.fair_work > 0);
    let load = world.owner_load(player);
    assert_eq!(load.route_searches, metrics.searches_started);
    assert_eq!(
        load.route_work,
        metrics.issue_work + metrics.fair_work + metrics.lookahead_work
    );

    let hash = world.canonical_hash();
    world.update_load(player, |row| *row = Default::default());
    assert_eq!(world.canonical_hash(), hash);
}
