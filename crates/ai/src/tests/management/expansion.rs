//! Expansion survives what #2037 made fatal: unreachable footprints, a
//! foundation nobody finishes, and a fresh threat on the way.
use aoe_sdk::{BuildingKind, Order};

use super::{Sent, kingdom};
use crate::play::buildorder;
use crate::play::constructor;
use crate::play::management::ManagementManager;
use crate::tests::fake::enemy;
use aoe_sdk::UnitKind;

/// Town Center origin of the realm: its first center.
fn origin(realm: &mut super::Kingdom) -> (i32, i32) {
    realm.world.town_center_center()
}

#[test]
fn a_footprint_the_builders_cannot_reach_falls_through_to_the_next_site() {
    let mut realm = kingdom(180, 4);
    let start = origin(&mut realm);
    // Builders cannot walk to the far south; the centre of the
    // settlement (the origin of the search) reaches everywhere.
    realm.world.route_fn = Some(Box::new(move |from, to| {
        (from == start || to.1 <= start.1 + 20).then(|| vec![to])
    }));
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    ManagementManager::default().expand(&mut ctx).unwrap();
    let builds = tape.orders().builds();
    assert_eq!(builds.len(), 1, "one site in the same decision: {builds:?}");
    assert!(
        builds[0].1.1 <= start.1 + 20,
        "the unreachable southern site was passed over: {builds:?}"
    );
}

#[test]
fn no_site_reachable_places_nothing_and_blacklists_nothing() {
    let mut realm = kingdom(180, 4);
    let start = origin(&mut realm);
    realm.world.route_fn = Some(Box::new(move |from, to| (from == start).then(|| vec![to])));
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    ManagementManager::default().expand(&mut ctx).unwrap();
    assert!(tape.orders().builds().is_empty());
    assert!(ctx.board.plans.is_empty());
    assert!(ctx.board.bad_sites.is_empty());
}

#[test]
fn expansion_waits_for_cover_while_an_enemy_stands_by() {
    let mut realm = kingdom(180, 4);
    let start = origin(&mut realm);
    realm.world.enemies = vec![enemy(9000, UnitKind::Spearman, (start.0 + 5, start.1 + 5))];
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    ManagementManager::default().expand(&mut ctx).unwrap();
    assert!(tape.orders().builds().is_empty());
    assert!(ctx.board.stats.contains_key("expansion_waits_for_cover"));
}

#[test]
fn an_unfinished_town_center_is_staffed_by_a_crew() {
    let mut realm = kingdom(40, 1);
    let mut foundation = crate::tests::fake::building(700, BuildingKind::TownCenter, (120, 50));
    foundation.complete = false;
    foundation.progress = 0;
    realm.world.buildings.push(foundation);
    // No progress for far longer than the stall.
    realm.world.tick = 20_000;
    realm.board.progress.insert(700, (0, 0));
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    constructor::step(&mut ctx).unwrap();
    let crews: Vec<usize> = tape
        .orders()
        .iter()
        .filter_map(|order| match order {
            Order::Construct { builders, .. } => Some(builders.len()),
            _ => None,
        })
        .collect();
    assert_eq!(crews, vec![4]);
}

#[test]
fn a_town_center_being_raised_counts_for_the_villager_target() {
    let mut realm = kingdom(40, 1);
    let tick = realm.world.tick;
    realm.board.plans.push(crate::blackboard::Plan {
        kind: BuildingKind::TownCenter,
        tile: (120, 50),
        tick,
    });
    let ctx = realm.ctx();
    let wanted = buildorder::villager_target(&ctx);
    assert_eq!(wanted, 2 * ctx.config.workers_per_center as usize);
}

#[test]
fn the_second_town_of_a_treeless_realm_goes_to_the_nearest_known_forest() {
    let mut realm = kingdom(60, 1);
    realm.world.economy.as_mut().unwrap().wood = 350;
    realm.world.nodes = [(300, 100), (190, 100)]
        .into_iter()
        .map(|tile| crate::tests::fake::node(tile.0 as u64, aoe_sdk::ResourceKind::Wood, tile))
        .collect();
    let tape = realm.tape();
    ManagementManager::default()
        .expand(&mut realm.ctx())
        .unwrap();
    assert_eq!(
        tape.orders().builds(),
        vec![(BuildingKind::TownCenter, (193, 103))]
    );
}

#[test]
fn isolated_town_skips_inaccessible_local_and_distant_timber() {
    for x in [80, 160] {
        let mut realm = kingdom(60, 1);
        realm.economy().wood = 350;
        realm.world.route_fn = Some(Box::new(|a, b| (b.0 < 70).then_some(vec![a, b])));
        realm.world.nodes = [(x, 52), (52, 190)]
            .into_iter()
            .map(|tile| crate::tests::fake::node(tile.0 as u64, aoe_sdk::ResourceKind::Wood, tile))
            .collect();
        ManagementManager::default()
            .expand(&mut realm.ctx())
            .unwrap();
        assert_eq!(
            realm.tape().orders().builds(),
            [(BuildingKind::TownCenter, (55, 193))]
        );
    }
}

#[test]
fn expansion_tries_reachable_timber_after_a_grove_spends_the_land_budget() {
    let mut realm = kingdom(60, 1);
    realm.economy().wood = 350;
    realm.world.route_fn = Some(Box::new(|a, b| (b.0 < 70).then_some(vec![a, b])));
    realm.world.nodes = [(80, 52), (80, 56), (80, 60), (80, 64), (80, 68), (52, 190)]
        .into_iter()
        .enumerate()
        .map(|(i, tile)| {
            crate::tests::fake::node(9000 + i as u64, aoe_sdk::ResourceKind::Wood, tile)
        })
        .collect();
    let mut manager = ManagementManager::default();
    manager.expand(&mut realm.ctx()).unwrap();
    assert!(realm.tape().orders().builds().is_empty());
    realm.world.tick += 1000;
    manager.expand(&mut realm.ctx()).unwrap();
    assert_eq!(
        realm.tape().orders().builds(),
        [(BuildingKind::TownCenter, (55, 193))]
    );
}

#[test]
fn keeps_founding_centers_despite_a_distant_enemy_farm() {
    use crate::tests::fake::{building, foreign_building};

    let mut realm = kingdom(180, 1);
    let mut farm = foreign_building(9000, BuildingKind::Farm, (50, 170));
    farm.visible = false;
    realm.world.enemy_buildings.push(farm);
    let tape = realm.tape();
    let mut manager = ManagementManager::default();
    let mut founded = 0;
    for _ in 0..8 {
        realm.world.tick += 1000;
        manager.expand(&mut realm.ctx()).unwrap();
        let builds = tape.orders().builds();
        let Some(&(kind, tile)) = builds.get(founded) else {
            continue;
        };
        assert_eq!(kind, BuildingKind::TownCenter);
        // Complete the order before the next decision.
        realm.board.plans.clear();
        realm.push_building(building(700 + founded as u32, kind, tile));
        founded += 1;
    }
    assert!(founded >= 4, "only {founded} new Town Centers");
}

#[test]
fn rejects_a_footprint_with_a_raider_beside_it() {
    let mut realm = kingdom(180, 1);
    realm.world.enemies = vec![enemy(9000, UnitKind::Spearman, (98, 53))];
    realm.world.site_fn = Some(Box::new(|_, _, _, _| Some((96, 51))));
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    ManagementManager::default().expand(&mut ctx).unwrap();
    assert!(tape.orders().builds().is_empty());
    assert!(ctx.board.stats.contains_key("expansion_waits_for_cover"));
}

#[test]
fn uses_explored_land_short_of_the_preferred_ring() {
    let mut realm = kingdom(180, 1);
    let home = origin(&mut realm);
    realm.world.known_fn = Some(Box::new(move |tile| {
        crate::geometry::dist(home, tile) <= 40.0
    }));
    realm.world.site_fn = Some(Box::new(|_, near, _, _| Some((near.0 - 2, near.1 - 2))));
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    ManagementManager::default().expand(&mut ctx).unwrap();
    let builds = tape.orders().builds();
    assert_eq!(builds.len(), 1);
    let (x, y) = builds[0].1;
    let distance = crate::geometry::dist(home, (x + 2, y + 2));
    assert!((f64::from(ctx.config.settlement_spacing)..=40.0).contains(&distance));
}

#[test]
fn builders_at_another_town_under_attack_wait_for_cover() {
    let mut realm = kingdom(180, 2);
    for unit in &mut realm.world.units {
        unit.x = 122;
        unit.y = 52;
    }
    realm.world.enemies = vec![enemy(9000, UnitKind::Spearman, (123, 52))];
    realm.world.site_fn = Some(Box::new(|_, _, _, _| Some((85, 50))));
    let tape = realm.tape();
    ManagementManager::default()
        .expand(&mut realm.ctx())
        .unwrap();
    assert!(tape.orders().builds().is_empty());
}

#[test]
fn spacing_is_measured_between_centers_even_west_of_home() {
    let mut realm = kingdom(180, 1);
    let (x, y) = origin(&mut realm);
    realm.world.site_fn = Some(Box::new(move |_, _, _, _| Some((x - 29, y))));
    let tape = realm.tape();
    ManagementManager::default()
        .expand(&mut realm.ctx())
        .unwrap();
    assert!(tape.orders().builds().is_empty());
}

#[test]
fn a_funded_town_still_checks_the_crew_after_other_managers_spend_their_land_queries() {
    for reachable in [false, true] {
        let mut realm = kingdom(360, 6);
        let start = origin(&mut realm);
        realm.world.route_fn = Some(Box::new(move |from, to| {
            (reachable || from == start || to.0 < 20).then_some(vec![from, to])
        }));
        let tape = realm.tape();
        for attempt in 0..=6 {
            realm.world.tick += 1000;
            let mut ctx = realm.ctx();
            let full = ctx.config.land_queries_per_decision;
            let reserve = ctx.config.idle_land_query_reserve.min(full / 2);
            ctx.land_query_limit = full - reserve;
            for i in 0..ctx.land_query_limit {
                assert!(ctx.land_reachable(start, (10, 10 + i as i32)));
            }
            assert!(ctx.land_budget_exhausted());
            ManagementManager::default().expand(&mut ctx).unwrap();
            let built = attempt == 6 && reachable;
            assert_eq!(tape.orders().builds().len(), usize::from(built));
            assert_eq!(ctx.land_query_limit, full - reserve);
            ctx.land_query_limit = full;
            let remaining = if attempt < 6 {
                reserve
            } else {
                reserve.div_ceil(2)
            };
            for i in 0..remaining {
                assert!(ctx.land_reachable(start, (11, 10 + i as i32)));
            }
        }
        assert_eq!(realm.board.expansion_starved, if reachable { 0 } else { 6 });
    }
}

/// Its other old buildings still cost wood; it does not wait for their bill.
#[test]
fn a_realm_that_lost_its_town_center_rebuilds_it_before_saving_for_the_wood_bill() {
    let price = crate::roster::building_price(BuildingKind::TownCenter)[1];
    for (standing, wood, ordered) in [(0, price, 1), (1, price + 75, 0), (1, price + 76, 1)] {
        let mut realm = kingdom(180, 1);
        if standing == 0 {
            let center = BuildingKind::TownCenter;
            realm.world.buildings.retain(|b| b.kind != center);
        }
        realm.economy().wood = wood;
        realm.economy().wood_upkeep_per_minute = 76;
        let tape = realm.tape();
        ManagementManager::default()
            .expand(&mut realm.ctx())
            .unwrap();
        let builds = tape.orders().builds();
        assert_eq!(builds.len(), ordered, "{standing} standing, {wood} wood");
    }
}
