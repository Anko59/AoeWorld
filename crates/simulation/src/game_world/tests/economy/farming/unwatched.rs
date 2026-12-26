//! Office mode for farms (#1370 B2): a farmer no person watches banks what
//! its farm grows, a load a trip, and walks no trip to the Mill.
use super::*;
use crate::HumanView;

/// Food banked and farm return routes asked for over 6,000 ticks of one
/// farmer at its farm beside the Mill; a person at seat 1 looks at the farm
/// when `watched`, else far away.
fn farmed(watched: bool) -> (u32, u64) {
    let (mut world, _, _, farm) = mill_and_farm();
    finish(&mut world, farm, 700);
    world.set_unwatched_trips(true);
    world.set_human_seats(&[PlayerId(1)]);
    let look = if watched {
        at(100, 100)
    } else {
        at(2_000, 2_000)
    };
    world.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(look.x - 16, look.y - 16, 64, 36),
        unit_zoom: true,
    }]);
    let (food, routes) = (stock(&world).0, world.gather_work().farm_return_routes);
    advance(&mut world, 6_000);
    (
        stock(&world).0 - food,
        world.gather_work().farm_return_routes - routes,
    )
}

#[test]
fn an_unwatched_farmer_banks_the_watched_food_within_fifteen_percent_without_routes() {
    let (watched, watched_routes) = farmed(true);
    let (unwatched, unwatched_routes) = farmed(false);
    assert!(
        watched > 0 && watched_routes > 0,
        "{watched} {watched_routes}"
    );
    let gap = (f64::from(unwatched) - f64::from(watched)) / f64::from(watched);
    assert!(
        gap.abs() <= 0.15,
        "food: unwatched {unwatched} against watched {watched} ({:+.1}%)",
        gap * 100.0
    );
    assert_eq!(
        unwatched_routes, 0,
        "unwatched farm return routes (watched {watched_routes})"
    );
}

fn saved_field(x: i32, human: PlayerId) -> (GameWorld, EntityId) {
    let (mut original, builder, _, farm) = mill_and_farm();
    finish(&mut original, farm, 700);
    original.issue_stop(PlayerId(0), builder).unwrap();
    let worker = villager_at(&mut original, x, 107);
    original.issue_farm(PlayerId(0), worker, farm).unwrap();
    let mut fresh = world();
    fresh.set_human_seats(&[human]);
    fresh.set_unwatched_trips(true);
    let (restored, report) =
        crate::game_world::tests::snapshot_roundtrip::roundtrip(&original, fresh);
    assert_eq!(report.units_lost + report.buildings_lost, 0);
    assert_eq!(stock(&original), stock(&restored));
    (restored, worker)
}

#[test]
fn restored_trips_still_pay_the_walk_to_the_field() {
    fn first_load(x: i32) -> usize {
        let (mut game, worker) = saved_field(x, PlayerId(1));
        assert_eq!(game.route_metrics.restored_trips, 1);
        assert!(game.movement_order(worker).is_none());
        let before = stock(&game).0;
        (1..=6000)
            .find(|_| {
                game.advance();
                stock(&game).0 > before
            })
            .expect("the farmer must deliver")
    }
    let near = first_load(104);
    let far = first_load(155);
    assert!(
        near > 1 && far > near,
        "first load nearby {near}, distant {far}"
    );
}

#[test]
fn a_persons_saved_farmer_keeps_its_physical_approach() {
    let (game, worker) = saved_field(145, PlayerId(0));
    assert_eq!(game.route_metrics.restored_trips, 0);
    assert!(game.movement_order(worker).is_some());
}

#[test]
fn the_departure_delay_is_paid_only_on_the_first_trip() {
    let (mut game, worker) = saved_field(104, PlayerId(1));
    // The first delivery is phased over the time to gather one piece, at
    // least one second. A farmer earns 53 hundredths a second before bonuses.
    let farmer = game.unit(worker).unwrap();
    let load = u64::from(game.gather_capacity(&farmer, true));
    let hz = u64::from(game.config.tick_hz);
    let multiplier =
        game.civilisation_gather_multiplier(farmer.player, crate::civilisation::GatherSource::Farm);
    let work = (load * hz * 1_000_000).div_ceil(53 * u64::from(multiplier));
    let phase = u64::from(worker.0).wrapping_mul(0xD6E8_FEB8_6659_FD93) >> 32;
    let delay = phase % (work / load).max(hz);
    assert_eq!(game.route_metrics.departure_delay, delay);
    let food = stock(&game).0;
    advance(&mut game, 4000);
    assert!(stock(&game).0 > food);
    assert_eq!(game.route_metrics.departure_delay, delay);
}

#[test]
fn the_last_office_delivery_releases_the_plot_for_reseeding() {
    let (mut w, worker, mill, farm) = mill_and_farm();
    finish(&mut w, farm, 700);
    w.issue_farm_reseed(PlayerId(0), mill, true).unwrap();
    w.building_mut(farm).unwrap().food_remaining = Some(1);
    w.set_unwatched_trips(true);
    w.set_human_seats(&[PlayerId(1)]);
    for _ in 0..3000 {
        w.advance();
        if stock(&w).0 == 1 {
            w.advance();
            assert!(!w.building(farm).unwrap().is_complete());
            assert!(w.economy.builders.contains_key(&worker));
            return;
        }
    }
    panic!("no final delivery");
}

#[test]
fn an_office_farmer_has_work_before_the_first_trip() {
    let (mut w, worker, _, farm) = mill_and_farm();
    finish(&mut w, farm, 700);
    w.issue_stop(PlayerId(0), worker).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    w.issue_farm(PlayerId(0), worker, farm).unwrap();
    assert!(w.movement_order(worker).is_none());
    assert_eq!(
        w.worker_activity(&w.unit(worker).unwrap()),
        UnitTask::Moving
    );
}

/// Food banked over 40 minutes by a farmer with Hand Cart, who carries more
/// than the ordinary farm store holds, at a farm that does not run out.
fn carted(watched: bool) -> u32 {
    let (mut world, worker, _, farm) = mill_and_farm();
    finish(&mut world, farm, 700);
    world.building_mut(farm).unwrap().food_remaining = Some(5_000);
    let owner = world.economy.players.get_mut(&PlayerId(0)).unwrap();
    owner.researched |= crate::Tech::Wheelbarrow.bit() | crate::Tech::HandCart.bit();
    world.wake_player_gatherers(PlayerId(0));
    let farmer = world.unit(worker).unwrap();
    assert!(world.gather_capacity(&farmer, true) > 15);
    world.set_unwatched_trips(true);
    world.set_human_seats(&[PlayerId(1)]);
    let look = if watched {
        at(100, 100)
    } else {
        at(2_000, 2_000)
    };
    world.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(look.x - 16, look.y - 16, 64, 36),
        unit_zoom: true,
    }]);
    let food = stock(&world).0;
    let ticks = 2_400 * world.config.tick_hz;
    advance(&mut world, ticks);
    stock(&world).0 - food
}

#[test]
fn an_unwatched_farmer_with_hand_cart_banks_the_watched_food() {
    let (watched, unwatched) = (carted(true), carted(false));
    assert!(watched > 0);
    let gap = (f64::from(unwatched) - f64::from(watched)) / f64::from(watched);
    assert!(
        gap.abs() <= 0.05,
        "food: unwatched {unwatched} against watched {watched} ({:+.1}%)",
        gap * 100.0
    );
}
