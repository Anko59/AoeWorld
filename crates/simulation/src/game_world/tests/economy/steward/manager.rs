use super::*;
use crate::{STEWARD_RULES, StewardSettings};
mod growth;
mod safety;
mod siege;
mod strays;

/// Villager training is off by default; tests that expect it switch it on.
pub(super) fn training_on(w: &mut GameWorld, steward: EntityId) {
    w.issue_steward_settings(
        PlayerId(0),
        steward,
        StewardSettings {
            training: true,
            ..StewardSettings::default()
        },
    )
    .unwrap();
}

pub(super) fn active() -> (GameWorld, EntityId, EntityId) {
    let (mut w, town_center) = setup();
    let id = trained(&mut w, town_center);
    w.issue_garrison(PlayerId(0), id, town_center).unwrap();
    advance(&mut w, 2);
    // Census/reseed tests isolate the economy: a wolf killing a worker should
    // correctly trigger a replacement, which is covered separately from a
    // shelter operation preserving the number of living residents.
    let wolves: Vec<_> = w
        .animals()
        .filter(|a| a.kind == crate::AnimalKind::Wolf)
        .map(|a| a.id)
        .collect();
    for wolf in wolves {
        w.strike_animal(wolf, id, u16::MAX);
    }
    (w, town_center, id)
}

/// Long enough for one full visit of every domain.
pub(super) fn pass(w: &mut GameWorld) {
    advance(w, STEWARD_RULES.full_visit_ticks as u32);
}

#[test]
fn a_steward_builds_a_house_when_population_space_runs_out() {
    for extra in [18, 25] {
        let (mut world, _, steward) = active();
        training_on(&mut world, steward);
        let center = world
            .player_buildings_of(PlayerId(0), BuildingKind::TownCenter)
            .next()
            .unwrap()
            .id;
        while !world.building(center).unwrap().production_queue.is_empty() {
            world
                .cancel_production_head_for_test(PlayerId(0), center)
                .unwrap();
        }
        for index in 0..extra {
            let tile = TileCoord::new(120 + 2 * (index % 5), 120 + 2 * (index / 5));
            world
                .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(tile).unwrap())
                .unwrap();
        }
        assert_eq!(
            world.player_economy(PlayerId(0)).unwrap().population_used,
            5 + extra as u32
        );
        pass(&mut world);
        assert_eq!(
            world.building(center).unwrap().production_queue.is_empty(),
            extra == 25
        );
        assert!(
            world
                .player_buildings_of(PlayerId(0), BuildingKind::House)
                .any(|b| !b.is_complete())
        );
    }
}

#[test]
fn economy_waits_for_home_garrison_and_releases_control_on_ejection() {
    let (mut w, town_center) = setup();
    let id = trained(&mut w, town_center);
    let workers: Vec<_> = w
        .units()
        .filter(|u| u.kind == UnitKind::Villager)
        .map(|u| u.id)
        .collect();
    pass(&mut w);
    assert!(workers.iter().all(|id| w.steward_controller(*id).is_none()));
    assert!(w.buildings().all(|b| b.production_queue.is_empty()));
    w.issue_garrison(PlayerId(0), id, town_center).unwrap();
    pass(&mut w);
    assert!(
        workers
            .iter()
            .any(|worker| w.steward_controller(*worker) == Some(id))
    );
    w.issue_ungarrison(PlayerId(0), town_center, Some(id))
        .unwrap();
    assert!(workers.iter().all(|id| w.steward_controller(*id).is_none()));
    pass(&mut w);
    assert_eq!(w.steward_work().domains, 0);
}

#[test]
fn domain_is_a_circle_and_never_touches_military_foreign_or_outside_workers() {
    let (mut w, _, _) = active();
    let mut untouched = Vec::new();
    for (player, kind, tile) in [
        (PlayerId(0), UnitKind::Villager, TileCoord::new(220, 92)),
        (PlayerId(0), UnitKind::Villager, TileCoord::new(170, 170)),
        (PlayerId(1), UnitKind::Villager, TileCoord::new(90, 115)),
        (PlayerId(0), UnitKind::Scout, TileCoord::new(115, 90)),
    ] {
        let id = w
            .spawn_kind(player, kind, WorldPosition::from_tile_center(tile).unwrap())
            .unwrap();
        untouched.push(id);
    }
    pass(&mut w);
    for id in untouched {
        assert_eq!(w.steward_controller(id), None);
        assert_eq!(w.gathering_kind(id), None);
        assert!(!w.economy.builders.contains_key(&id));
        assert!(w.movement_order(id).is_none());
    }
}

#[test]
fn a_manual_order_takes_a_worker_out_until_it_is_idle_again() {
    let (mut w, _, steward) = active();
    pass(&mut w);
    let id = w
        .units()
        .find(|u| w.steward_controller(u.id) == Some(steward))
        .unwrap()
        .id;
    let destination = WorldPosition::from_tile_center(TileCoord::new(130, 69)).unwrap();
    w.issue_move(id, destination).unwrap();
    assert_eq!(w.steward_controller(id), None);
    for _ in 0..4 {
        pass(&mut w);
        assert_eq!(w.steward_controller(id), None);
        assert_eq!(w.movement_order(id).unwrap().destination, destination);
    }
    w.issue_stop(PlayerId(0), id).unwrap();
    pass(&mut w);
    assert_eq!(w.steward_controller(id), Some(steward));
}

#[test]
fn training_counts_existing_workers_all_tc_queues_and_sheltered_villagers() {
    let (mut w, _, steward) = active();
    training_on(&mut w, steward);
    for i in 0..200 {
        w.insert_building(
            PlayerId(0),
            BuildingKind::House,
            aoe_core::TileRect::from_xywh(3 + (i % 70) * 3, 180 + (i / 70) * 3, 2, 2),
            true,
        )
        .unwrap();
    }
    let second = w
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(110, 70, 4, 4),
            true,
        )
        .unwrap();
    for i in 0..95 {
        w.spawn_villager(
            PlayerId(0),
            WorldPosition::from_tile_center(TileCoord::new(115 + (i % 10) * 2, 105 + (i / 10) * 2))
                .unwrap(),
        )
        .unwrap();
    }
    let tc = w
        .player_buildings_of(PlayerId(0), BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    w.issue_train(PlayerId(0), tc, UnitKind::Villager).unwrap();
    w.issue_train(PlayerId(0), second, UnitKind::Villager)
        .unwrap();
    pass(&mut w);
    let queued = |w: &GameWorld| {
        w.buildings()
            .flat_map(|b| b.queued_units().collect::<Vec<_>>())
            .filter(|&kind| kind == UnitKind::Villager)
            .count()
    };
    assert_eq!(
        queued(&w),
        2,
        "98 residents plus two reserved births, across both TCs"
    );
    assert_eq!(w.building(second).unwrap().production_queue.len(), 1);
    advance(&mut w, 600);
    assert_eq!(
        w.units().filter(|u| u.kind == UnitKind::Villager).count(),
        100
    );
    assert_eq!(queued(&w), 0);
    // A manually sheltered resident still belongs to the economic census.
    let worker = w.units().find(|u| u.kind == UnitKind::Villager).unwrap().id;
    w.issue_garrison(PlayerId(0), worker, tc).unwrap();
    advance(&mut w, 1_000);
    assert!(
        w.building(tc)
            .unwrap()
            .garrison
            .iter()
            .any(|g| g.unit.id == worker)
    );
    assert_eq!(queued(&w), 0);
    let lost = w
        .units()
        .find(|u| u.kind == UnitKind::Villager && u.hp > 0)
        .unwrap()
        .id;
    w.kill_unit(w.lookup[&lost]);
    pass(&mut w);
    assert_eq!(queued(&w), 1, "a death frees exactly one economic slot");
}

#[test]
fn manager_builds_a_mill_and_farms_and_prepays_normal_reseeds() {
    let (mut w, _, steward) = active();
    // No map resource nodes: the food fallback must use ordinary construction.
    advance(&mut w, 2_500);
    let mill = w
        .player_buildings_of(PlayerId(0), BuildingKind::Mill)
        .find(|b| b.is_complete())
        .unwrap();
    assert!(mill.farm_reseeds > 0);
    let farm = w
        .player_buildings_of(PlayerId(0), BuildingKind::Farm)
        .find(|b| b.is_complete())
        .unwrap()
        .id;
    let plot = w.building(farm).unwrap().footprint;
    let farmer = w
        .units()
        .find(|u| u.task == UnitTask::Farming && plot.contains(u.position.tile_floor()))
        .unwrap()
        .id;
    assert_eq!(w.steward_controller(farmer), Some(steward));
    w.building_mut(farm).unwrap().food_remaining = Some(0);
    // A direct state edit, not an event: wake the dozing farmer by hand.
    w.economy
        .gatherers
        .wake_target(crate::game_world::economy::WorkTarget::Farm(farm));
    advance(&mut w, 2_000);
    assert!(
        w.building(farm).unwrap().food_remaining.unwrap() > 0,
        "normal reseed rebuilt the same plot"
    );
}

#[test]
fn deterministic_manager_replays_orders_control_and_budget_counts() {
    let (mut a, _, _) = active();
    let (mut b, _, _) = active();
    for tick in 0..300 {
        if tick == 100 {
            for w in [&mut a, &mut b] {
                let id = w.units().find(|u| u.kind == UnitKind::Villager).unwrap().id;
                w.issue_move(
                    id,
                    WorldPosition::from_tile_center(TileCoord::new(120, 70)).unwrap(),
                )
                .unwrap();
            }
        }
        a.advance();
        b.advance();
        assert_eq!(a.canonical_hash(), b.canonical_hash(), "tick {tick}");
        assert_eq!(a.steward_work(), b.steward_work());
    }
}

#[test]
fn an_idle_worker_delivers_a_load_even_when_its_resource_is_gone() {
    let (mut world, _, steward) = active();
    let player = PlayerId(0);
    let at = WorldPosition::from_tile_center(TileCoord::new(83, 92)).unwrap();
    let worker = world.spawn_villager(player, at).unwrap();
    let state = &mut world.units[world.lookup[&worker]].state;
    state.carried = Some(crate::CarriedResource {
        kind: aoe_map::ResourceKind::Wood,
        amount: 5,
    });
    state.task = crate::UnitTask::Carrying;
    let wood = aoe_map::ResourceKind::Wood as usize;
    for _ in 0..20 * 20 {
        world.advance();
        if world.unit(worker).unwrap().task == crate::UnitTask::Returning {
            break;
        }
    }
    assert_eq!(world.steward_controller(worker), Some(steward));
    assert_eq!(world.unit(worker).unwrap().task, crate::UnitTask::Returning);

    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(world.config()).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(
        restored.unit(worker).unwrap().task,
        crate::UnitTask::Returning
    );
    for world in [&mut world, &mut restored] {
        for _ in 0..20 * 20 {
            world.advance();
            if world.unit(worker).unwrap().carried.is_none() {
                break;
            }
        }
        assert_eq!(world.unit(worker).unwrap().carried, None);
        assert_eq!(world.recent_deliveries(player)[wood], 5);
    }
}

#[test]
fn a_loaded_worker_builds_a_depot_on_its_side_of_a_blocked_crossing() {
    assert_blocked_depot_recovered(true);
}

#[test]
fn an_unreachable_foundation_does_not_block_a_reachable_depot() {
    assert_blocked_depot_recovered(false);
}

fn assert_blocked_depot_recovered(old_camp_complete: bool) {
    let (mut world, _, steward) = active();
    let player = PlayerId(0);
    // Towers block soldiers and villagers while the land remains in the
    // same Steward's walking territory. The nearby old camp is across them.
    let pocket = aoe_core::TileRect::from_xywh(103, 105, 9, 9);
    for y in pocket.min.y..pocket.max.y {
        for x in pocket.min.x..pocket.max.x {
            if x == pocket.min.x
                || x == pocket.max.x - 1
                || y == pocket.min.y
                || y == pocket.max.y - 1
            {
                world
                    .insert_building(
                        player,
                        BuildingKind::WatchTower,
                        aoe_core::TileRect::from_xywh(x, y, 1, 1),
                        true,
                    )
                    .unwrap();
            }
        }
    }
    let old_camp = world
        .insert_building(
            player,
            BuildingKind::LumberCamp,
            aoe_core::TileRect::from_xywh(106, 102, 2, 2),
            old_camp_complete,
        )
        .unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(107, 109)).unwrap();
    let worker = world.spawn_villager(player, at).unwrap();
    if !old_camp_complete {
        world
            .economy
            .stewards
            .controlled
            .insert(worker, (steward, aoe_map::ResourceKind::Wood));
        world
            .economy
            .steward_homes
            .get_mut(&steward)
            .unwrap()
            .workers
            .insert(worker);
        assert_eq!(world.steward_controller(worker), Some(steward));
    }
    let state = &mut world.units[world.lookup[&worker]].state;
    state.carried = Some(crate::CarriedResource {
        kind: aoe_map::ResourceKind::Wood,
        amount: 10,
    });
    state.task = crate::UnitTask::Carrying;
    for _ in 0..20 * 100 {
        world.advance();
        if world.unit(worker).unwrap().carried.is_none() {
            break;
        }
    }
    assert_eq!(world.steward_controller(worker), Some(steward));
    assert_eq!(world.unit(worker).unwrap().carried, None);
    if !old_camp_complete {
        assert!(!world.building(old_camp).unwrap().is_complete());
    }
    assert_eq!(
        world.recent_deliveries(player)[aoe_map::ResourceKind::Wood as usize],
        10
    );
    assert!(
        world
            .player_buildings_of(player, BuildingKind::LumberCamp)
            .any(|b| { b.is_complete() && pocket.contains(b.footprint.min) })
    );
}

#[test]
fn a_domain_without_waiting_villagers_waits_for_its_full_visit_and_a_new_one_wakes_it() {
    let (mut w, town_center, steward) = active();
    let field: Vec<_> = w
        .units()
        .filter(|u| u.kind == UnitKind::Villager)
        .map(|u| u.id)
        .collect();
    for id in field {
        w.remove_unit(id);
    }
    pass(&mut w);
    pass(&mut w);
    let full = w.config().ticks(STEWARD_RULES.full_visit_ticks);
    let period = w.config().ticks(STEWARD_RULES.period_ticks);
    let mut visits = 0;
    for _ in 0..2 * full {
        w.advance();
        visits += w.steward_work().domains;
    }
    assert_eq!(
        visits as u64, 2,
        "no villager waits: one visit per full period, not one per {period} ticks"
    );
    let center = w.building(town_center).unwrap().footprint;
    let at = TileCoord::new(center.max.x + 2, center.min.y);
    let newcomer = w
        .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(at).unwrap())
        .unwrap();
    advance(&mut w, period as u32 + 1);
    assert_eq!(
        w.steward_controller(newcomer),
        Some(steward),
        "an idle villager is taken on the domain's next turn"
    );
}

#[test]
fn a_stalled_worker_wakes_its_domain_once_not_on_every_turn() {
    let (mut w, town_center, steward) = active();
    let field: Vec<_> = w
        .units()
        .filter(|u| u.kind == UnitKind::Villager)
        .map(|u| u.id)
        .collect();
    for id in field {
        w.remove_unit(id);
    }
    let center = w.building(town_center).unwrap().footprint;
    let at = TileCoord::new(center.max.x + 2, center.min.y);
    let worker = w
        .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(at).unwrap())
        .unwrap();
    pass(&mut w);
    pass(&mut w);
    assert_eq!(w.steward_controller(worker), Some(steward));
    let timeout = crate::STEWARD_STALL_SECONDS * u64::from(w.config().tick_hz);
    let since = w.tick.0.saturating_sub(timeout + 1);
    let home = w.economy.steward_homes.get_mut(&steward).unwrap();
    // Between full visits, as a worker queued for a drop-off past its
    // interval: the watchdog keeps `since` while it retries.
    home.visit_by = u64::MAX;
    let stall = home
        .stalls
        .get_mut(&worker)
        .expect("a working villager has a watchdog sample");
    (stall.since, stall.stalled) = (since, false);
    assert!(
        w.steward_wants_visit(steward),
        "a stall interval that just ran out wakes the domain"
    );
    let home = w.economy.steward_homes.get_mut(&steward).unwrap();
    home.stalls.get_mut(&worker).unwrap().stalled = true;
    assert!(
        !w.steward_wants_visit(steward),
        "once marked stalled, the worker waits for the full visits"
    );
}
