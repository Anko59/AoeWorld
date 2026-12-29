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
mod selection;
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
