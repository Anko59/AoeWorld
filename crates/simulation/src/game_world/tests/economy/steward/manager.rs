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
fn manager_builds_a_mill_and_farms_and_prepays_normal_reseeds() {
    let (mut w, _, steward) = active();
    // No map resource nodes: the food fallback must use ordinary construction.
    advance(&mut w, 2_500);
    let mill = w
        .player_buildings_of(PlayerId(0), BuildingKind::Mill)
        .find(|b| b.is_complete())
        .unwrap();
    assert_eq!(mill.farm_reseeds, 0, "no field needs one yet");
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
    w.building_mut(farm).unwrap().food_remaining = Some(20);
    // A direct state edit, not an event: wake the dozing farmer by hand.
    w.economy
        .gatherers
        .wake_target(crate::game_world::economy::WorkTarget::Farm(farm));
    advance(&mut w, 2_000);
    assert!(
        w.building(farm).unwrap().food_remaining.unwrap() > 20,
        "normal reseed rebuilt the same plot"
    );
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
