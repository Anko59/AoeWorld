use super::super::*;
use super::{active, pass};
use crate::UnitTask;

/// A villager spawned at a tile, idle.
fn villager_at(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    w.spawn_villager(
        PlayerId(0),
        WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap(),
    )
    .unwrap()
}

/// Two Stewards on two Town Centers, 60 tiles apart.
fn two_towns() -> (GameWorld, EntityId, EntityId) {
    let (mut w, a_town_center) = setup();
    let b_town_center = w
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            TileRect::from_xywh(150, 90, 4, 4),
            true,
        )
        .unwrap();
    let a = trained(&mut w, a_town_center);
    w.issue_garrison(PlayerId(0), a, a_town_center).unwrap();
    advance(&mut w, 2);
    let b = trained(&mut w, b_town_center);
    w.issue_garrison(PlayerId(0), b, b_town_center).unwrap();
    advance(&mut w, 2);
    (w, a, b)
}

#[test]
fn a_villager_idle_a_minute_outside_every_domain_is_taken_in_and_walks_to_its_steward() {
    let (mut w, _, steward) = active();
    // About 113 tiles from the Town Center: outside its 100-tile domain.
    let stray = villager_at(&mut w, 10, 10);
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    pass(&mut w);
    assert_eq!(w.steward_strays_adopted(), 1);
    let counts = w.counters();
    assert_eq!((counts["stray_searches"], counts["stray_misses"]), (1, 0));
    assert_eq!(counts["stray_tiles"], 1, "the first tile will do");
    assert_eq!(counts["town_maps"], 1);
    assert!(
        w.economy
            .stewards
            .transfers
            .iter()
            .any(|(&worker, &dest)| worker == stray && dest == steward)
    );
    let walking = w.unit(stray).unwrap();
    assert!(walking.moving || walking.task == UnitTask::Moving);
}

#[test]
fn a_saved_idle_stamp_keeps_its_clock_so_the_stray_is_taken_in_at_a_minute() {
    let (mut w, _, steward) = active();
    let stray = villager_at(&mut w, 10, 10);
    let forty = 40 * w.config().tick_hz;
    advance(&mut w, forty);
    assert_eq!(w.steward_strays_adopted(), 0);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(w.config()).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(
        restored
            .economy
            .steward_idle_since
            .get(&(PlayerId(0), stray)),
        w.economy.steward_idle_since.get(&(PlayerId(0), stray))
    );
    let twenty = 21 * w.config().tick_hz;
    advance(&mut restored, twenty);
    pass(&mut restored);
    assert_eq!(restored.steward_strays_adopted(), 1);
    assert!(
        restored
            .economy
            .stewards
            .transfers
            .iter()
            .any(|(&worker, &dest)| worker == stray && dest == steward)
    );
}

#[test]
fn a_villager_idle_only_half_a_minute_is_not_taken_in() {
    let (mut w, _, _) = active();
    let stray = villager_at(&mut w, 10, 10);
    let ticks = 30 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert_eq!(w.steward_strays_adopted(), 0);
    assert!(!w.economy.stewards.transfers.contains_key(&stray));
}

#[test]
fn a_villager_on_a_manual_move_order_is_not_taken_in() {
    let (mut w, _, _) = active();
    let walker = villager_at(&mut w, 10, 10);
    // A long walk, so the order is still running after a minute.
    w.issue_move(
        walker,
        WorldPosition::from_tile_center(TileCoord::new(10, 200)).unwrap(),
    )
    .unwrap();
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    pass(&mut w);
    assert_eq!(w.steward_strays_adopted(), 0);
    assert!(!w.economy.stewards.transfers.contains_key(&walker));
}

#[test]
fn a_villager_inside_a_domain_keeps_the_normal_path() {
    let (mut w, _, _) = active();
    // Inside the 100-tile domain of the Town Center at (90, 90).
    let inside = villager_at(&mut w, 95, 90);
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    pass(&mut w);
    assert_eq!(w.steward_strays_adopted(), 0);
    assert!(!w.economy.stewards.transfers.contains_key(&inside));
}

#[test]
fn each_stray_is_taken_in_by_the_nearer_of_two_stewards() {
    let (mut w, a, b) = two_towns();
    let near_a = villager_at(&mut w, 10, 10);
    let near_b = villager_at(&mut w, 252, 90);
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    pass(&mut w);
    assert_eq!(w.steward_strays_adopted(), 2);
    let dest_of = |worker| {
        w.economy
            .stewards
            .transfers
            .iter()
            .find(|(id, _)| **id == worker)
            .map(|(_, &dest)| dest)
    };
    assert_eq!(dest_of(near_a), Some(a));
    assert_eq!(dest_of(near_b), Some(b));
}

fn set_cap(w: &mut GameWorld, steward: EntityId, cap: u8) {
    w.issue_steward_settings(
        PlayerId(0),
        steward,
        crate::StewardSettings {
            weights: [0, 100, 0, 0],
            cap,
            training: false,
        },
    )
    .unwrap();
}

#[test]
fn one_visit_takes_in_no_more_strays_than_the_domain_has_room_for() {
    let (mut w, _, steward) = active();
    let taken = |w: &GameWorld| {
        w.economy.steward_homes[&steward].workers.len()
            + w.economy.stewards.transfers.to(steward).count()
    };
    set_cap(&mut w, steward, 100);
    pass(&mut w);
    let cap = taken(&w) as u8 + 2;
    set_cap(&mut w, steward, cap);
    pass(&mut w);
    let room = usize::from(cap).saturating_sub(taken(&w));
    assert!(room >= 1, "the fixture needs room for a stray");
    for x in 10..16 {
        villager_at(&mut w, x, 10);
    }
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    pass(&mut w);
    let adopted = w.steward_strays_adopted() as usize;
    assert!(adopted >= 1 && adopted <= room, "{adopted} of room {room}");
}

#[test]
fn a_stray_goes_to_a_farther_steward_when_the_nearest_is_full() {
    let (mut w, a, b) = two_towns();
    set_cap(&mut w, a, 0);
    let stray = villager_at(&mut w, 10, 10);
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    pass(&mut w);
    assert_eq!(
        w.economy
            .stewards
            .transfers
            .iter()
            .find(|(id, _)| **id == stray)
            .map(|(_, &dest)| dest),
        Some(b),
        "the full nearer Steward must not block adoption"
    );
}

#[test]
fn an_idle_villager_holding_a_load_is_taken_in_too() {
    let (mut w, _, steward) = active();
    let stray = villager_at(&mut w, 10, 10);
    let index = w.lookup[&stray];
    w.units[index].state.carried = Some(crate::CarriedResource {
        kind: aoe_map::ResourceKind::Wood,
        amount: 5,
    });
    w.issue_stop(PlayerId(0), stray).unwrap();
    assert_eq!(w.unit(stray).unwrap().task, UnitTask::Carrying);
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    pass(&mut w);
    assert_eq!(
        w.economy
            .stewards
            .transfers
            .iter()
            .find(|(id, _)| **id == stray)
            .map(|(_, &dest)| dest),
        Some(steward)
    );
}

#[test]
fn a_stray_separated_from_every_steward_by_an_unbroken_wall_is_not_sent_around_or_through_it() {
    let (mut w, _, _) = active();
    // An unbroken wall from edge to edge between the stray and the only
    // Town Center: no walking route into that domain exists.
    for y in 0..w.config().height_tiles {
        w.insert_building(
            PlayerId(0),
            BuildingKind::StoneWall,
            TileRect::from_xywh(50, y, 1, 1),
            true,
        )
        .unwrap();
    }
    let stray = villager_at(&mut w, 10, 10);
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    pass(&mut w);
    assert_eq!(
        w.steward_strays_adopted(),
        0,
        "a villager that cannot walk into the domain must not be adopted by it"
    );
    let counts = w.counters();
    assert!(counts["stray_misses"] > 0);
    assert_eq!(counts["stray_searches"], counts["stray_misses"]);
    // A search that finds nothing has tried every tile round the town.
    assert!(counts["stray_tiles"] > 4 * counts["stray_searches"]);
    assert!(!w.economy.stewards.transfers.contains_key(&stray));
    let unit = w.unit(stray).unwrap();
    assert!(!unit.moving && unit.task != UnitTask::Moving);
}

#[test]
fn a_stray_goes_to_the_reachable_steward_when_the_nearest_is_across_an_unbroken_wall() {
    let (mut w, _, _) = two_towns();
    // A third Town Center, on the stray's side of the wall, farther away
    // in a straight line than either eastern Town Center.
    let west_town_center = w
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            TileRect::from_xywh(20, 200, 4, 4),
            true,
        )
        .unwrap();
    let west = trained(&mut w, west_town_center);
    w.issue_garrison(PlayerId(0), west, west_town_center)
        .unwrap();
    advance(&mut w, 2);
    for y in 0..w.config().height_tiles {
        w.insert_building(
            PlayerId(0),
            BuildingKind::StoneWall,
            TileRect::from_xywh(50, y, 1, 1),
            true,
        )
        .unwrap();
    }
    let stray = villager_at(&mut w, 10, 10);
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    pass(&mut w);
    assert_eq!(w.steward_strays_adopted(), 1);
    assert!(
        w.economy
            .stewards
            .transfers
            .iter()
            .any(|(&worker, &dest)| worker == stray && dest == west),
        "the reachable Steward must adopt the stray, not the nearer unreachable one"
    );
}

#[test]
fn a_persons_idle_villager_outside_every_domain_is_not_taken_in() {
    let (mut w, _, _) = active();
    w.set_human_seats(&[PlayerId(0)]);
    let stray = villager_at(&mut w, 10, 10);
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    pass(&mut w);
    assert_eq!(
        w.steward_strays_adopted(),
        0,
        "a person's villager outside the domain stays the person's own"
    );
    assert!(!w.economy.stewards.transfers.contains_key(&stray));
    let unit = w.unit(stray).unwrap();
    assert!(!unit.moving && unit.task != UnitTask::Moving);
}

#[test]
fn a_removed_villagers_idle_clock_is_dropped() {
    let (mut w, _, _) = active();
    let stray = villager_at(&mut w, 10, 10);
    let ticks = 10 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert!(
        w.economy
            .steward_idle_since
            .contains_key(&(PlayerId(0), stray))
    );
    w.kill_unit(w.lookup[&stray]);
    w.remove_unit(stray);
    assert!(
        !w.economy
            .steward_idle_since
            .contains_key(&(PlayerId(0), stray))
    );
}

#[test]
fn stray_cannot_use_ground_across_the_arrival_wall() {
    let (mut w, _, _) = active();
    for y in 0..w.config().height_tiles {
        w.insert_building(
            PlayerId(0),
            BuildingKind::StoneWall,
            TileRect::from_xywh(88, y, 1, 1),
            true,
        )
        .unwrap();
    }
    let stray = villager_at(&mut w, 10, 10);
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    pass(&mut w);
    assert!(!w.economy.stewards.transfers.contains_key(&stray));
    assert_eq!(w.steward_strays_adopted(), 0);
}

#[test]
fn steward_resumes_a_long_detour_across_visits() {
    long_detour(false);
}

fn detour_world() -> (GameWorld, EntityId, EntityId) {
    let mut world = GameWorld::new(WorldConfig::new(1024, 1024, Seed(7)).unwrap()).unwrap();
    let player = PlayerId(0);
    world
        .initialize_village(player, TileCoord::new(64, 64))
        .unwrap();
    let (mut w, _) = setup_in(world);
    let town = w
        .insert_building(
            player,
            BuildingKind::TownCenter,
            TileRect::from_xywh(606, 510, 4, 4),
            true,
        )
        .unwrap();
    let steward = trained(&mut w, town);
    w.issue_garrison(player, steward, town).unwrap();
    advance(&mut w, 2);
    for y in 256..768 {
        w.insert_building(
            player,
            BuildingKind::StoneWall,
            TileRect::from_xywh(512, y, 1, 1),
            true,
        )
        .unwrap();
    }
    let far = w
        .insert_building(
            player,
            BuildingKind::TownCenter,
            TileRect::from_xywh(98, 510, 4, 4),
            true,
        )
        .unwrap();
    let other = trained(&mut w, far);
    w.issue_garrison(player, other, far).unwrap();
    advance(&mut w, 2);
    (w, steward, other)
}

mod loaned;
mod misses;
mod selection;
mod together;

fn long_detour(office: bool) -> (GameWorld, EntityId) {
    let (mut w, steward, _) = detour_world();
    if office {
        w.set_human_seats(&[PlayerId(1)]);
        w.set_human_views(&[crate::HumanView {
            player: PlayerId(1),
            region: TileRect::from_xywh(0, 0, 64, 36),
            unit_zoom: true,
        }]);
    }
    let stray = villager_at(&mut w, 416, 512);
    let ticks = 60 * w.config().tick_hz;
    advance(&mut w, ticks);
    for _ in 0..16 {
        if w.economy.stewards.transfers.contains_key(&stray) {
            break;
        }
        pass(&mut w);
    }
    assert!(w.economy.stewards.transfers.contains_key(&stray));
    assert!(
        w.economy
            .stewards
            .transfers
            .to(steward)
            .any(|id| id == stray)
    );
    (w, stray)
}

#[test]
fn long_office_transfer_survives_a_harmless_edit() {
    let (mut w, worker) = long_detour(true);
    let (due, target) = w.economy.stewards.office_transfers[&worker];
    let ticks = due - w.tick.0 - 1;
    advance(&mut w, ticks as u32);
    w.insert_building(
        PlayerId(0),
        BuildingKind::StoneWall,
        TileRect::from_xywh(430, 525, 1, 1),
        true,
    )
    .unwrap();
    w.advance();
    assert_eq!(
        w.economy.stewards.office_transfers.get(&worker),
        Some(&(due, target))
    );
    assert!(w.economy.stewards.transfers.contains_key(&worker));
    finish_transfer(&mut w, worker);
    assert_eq!(w.unit(worker).unwrap().position, target);
    assert_eq!(w.region_stats().global_rebuilds, 0);
}

#[test]
fn long_office_transfer_cancels_when_the_wall_cuts_off_all_detours() {
    let (mut w, worker) = long_detour(true);
    let (due, _) = w.economy.stewards.office_transfers[&worker];
    let start = w.unit(worker).unwrap().position;
    let ticks = due - w.tick.0 - 1;
    advance(&mut w, ticks as u32);
    for y in (0..256).chain(768..1024) {
        w.insert_building(
            PlayerId(0),
            BuildingKind::StoneWall,
            TileRect::from_xywh(512, y, 1, 1),
            true,
        )
        .unwrap();
    }
    finish_transfer(&mut w, worker);
    assert!(!w.economy.stewards.transfers.contains_key(&worker));
    assert_eq!(w.unit(worker).unwrap().position, start);
    assert_eq!(w.unit(worker).unwrap().task, UnitTask::Idle);
}

fn finish_transfer(w: &mut GameWorld, worker: EntityId) {
    for _ in 0..64 {
        w.advance();
        if !w.economy.stewards.office_transfers.contains_key(&worker) {
            break;
        }
    }
    assert!(!w.economy.stewards.office_transfers.contains_key(&worker));
}
