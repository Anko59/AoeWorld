//! Villagers sheltered on a Steward's ground come out once it is calm.
use super::*;
use crate::game_world::tests::{snapshot_roundtrip::roundtrip, world};

const P0: PlayerId = PlayerId(0);

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn villagers(w: &mut GameWorld, count: i32) -> Vec<EntityId> {
    (0..count)
        .map(|i| w.spawn_villager(P0, at(84 + i % 5, 84 + i / 5)).unwrap())
        .collect()
}

fn hire(w: &mut GameWorld, town: EntityId) {
    w.issue_train(P0, town, UnitKind::Steward).unwrap();
    let ticks = 60 * w.config().tick_hz + 20;
    advance(w, ticks);
}

fn inside(w: &GameWorld, town: EntityId, kind: UnitKind) -> usize {
    let garrison = &w.building(town).unwrap().garrison;
    garrison.iter().filter(|g| g.unit.kind == kind).count()
}

fn seconds(w: &mut GameWorld, n: u32) {
    let ticks = n * w.config().tick_hz;
    advance(w, ticks);
}

#[test]
fn villagers_hidden_from_a_raid_come_out_again_also_after_a_load() {
    let (mut w, town) = setup();
    villagers(&mut w, 8);
    hire(&mut w, town);
    seconds(&mut w, 60);
    let raider = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(78, 84))
        .unwrap();
    seconds(&mut w, 30);
    assert!(inside(&w, town, UnitKind::Villager) > 0, "they hid");
    let (mut loaded, _) = roundtrip(&w, world());
    for w in [&mut w, &mut loaded] {
        // The Town Center's arrows may have killed it already.
        if let Some(&index) = w.lookup.get(&raider) {
            w.kill_unit(index);
        }
        seconds(w, 40);
        assert_eq!(inside(w, town, UnitKind::Villager), 0);
        assert_eq!(inside(w, town, UnitKind::Steward), 1);
    }
}

/// A conquered town's villagers carry no office's mark, and its full Town
/// Center kept the new Steward out.
#[test]
fn a_new_steward_lets_out_whoever_fills_its_town_center() {
    let (mut w, town) = setup();
    let building = w.building(town).unwrap();
    let full = i32::from(w.building_garrison_capacity(&building));
    for id in villagers(&mut w, full) {
        w.issue_garrison(P0, id, town).unwrap();
    }
    seconds(&mut w, 30);
    assert_eq!(inside(&w, town, UnitKind::Villager), full as usize);
    hire(&mut w, town);
    seconds(&mut w, 30);
    assert_eq!(inside(&w, town, UnitKind::Villager), 0);
    assert_eq!(inside(&w, town, UnitKind::Steward), 1);
}

#[test]
fn a_town_bell_keeps_them_inside() {
    let (mut w, town) = setup();
    villagers(&mut w, 5);
    hire(&mut w, town);
    w.issue_town_bell(P0, town).unwrap();
    seconds(&mut w, 60);
    let held = inside(&w, town, UnitKind::Villager);
    assert!(held > 0);
    seconds(&mut w, 30);
    assert_eq!(inside(&w, town, UnitKind::Villager), held);
}

/// Garrisons villagers by hand and lets them walk in.
fn box_in(w: &mut GameWorld, town: EntityId, ids: &[EntityId]) {
    for &id in ids {
        w.issue_garrison(P0, id, town).unwrap();
    }
    seconds(w, 30);
}

#[test]
fn a_hand_order_after_the_steward_took_office_keeps_them_in() {
    let (mut w, town) = setup();
    let ids = villagers(&mut w, 5);
    hire(&mut w, town);
    seconds(&mut w, 30);
    box_in(&mut w, town, &ids);
    seconds(&mut w, 60);
    assert_eq!(inside(&w, town, UnitKind::Villager), 5);
}

#[test]
fn a_captured_towns_villagers_come_out_under_its_new_owners_steward() {
    let (mut w, town) = setup();
    hire(&mut w, town);
    let theirs = w
        .insert_building(
            PlayerId(1),
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(110, 90, 4, 4),
            true,
        )
        .unwrap();
    let ids: Vec<_> = (0..5)
        .map(|i| w.spawn_villager(PlayerId(1), at(108, 90 + i)).unwrap())
        .collect();
    for id in ids {
        w.issue_garrison(PlayerId(1), id, theirs).unwrap();
    }
    seconds(&mut w, 30);
    assert_eq!(inside(&w, theirs, UnitKind::Villager), 5);
    w.transfer_conquered_buildings(PlayerId(1), P0);
    seconds(&mut w, 40);
    assert_eq!(inside(&w, theirs, UnitKind::Villager), 0);
}

#[test]
fn a_new_steward_takes_over_the_boxed_in_of_its_whole_domain() {
    let (mut w, town) = setup();
    let tower = w
        .insert_building(
            P0,
            BuildingKind::WatchTower,
            aoe_core::TileRect::from_xywh(100, 80, 1, 1),
            true,
        )
        .unwrap();
    let ids = villagers(&mut w, 3);
    box_in(&mut w, tower, &ids);
    assert_eq!(inside(&w, tower, UnitKind::Villager), 3);
    hire(&mut w, town);
    seconds(&mut w, 40);
    assert_eq!(inside(&w, tower, UnitKind::Villager), 0);
}

#[test]
fn whom_a_dead_steward_left_inside_comes_out_once_calm() {
    stranded_villagers_come_out(false);
}

#[test]
fn a_computer_realms_stranded_villagers_come_out_too() {
    stranded_villagers_come_out(true);
}

/// Villagers hide from a raid, then the Steward dies. A realm that turns out
/// to be a computer's (`computer`) has the same villagers locked in there.
fn stranded_villagers_come_out(computer: bool) {
    let (mut w, town) = setup();
    villagers(&mut w, 8);
    hire(&mut w, town);
    seconds(&mut w, 60);
    let raider = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(78, 84))
        .unwrap();
    seconds(&mut w, 30);
    let hid = inside(&w, town, UnitKind::Villager);
    assert!(hid > 0, "they hid");
    let steward = w
        .building(town)
        .unwrap()
        .garrison
        .iter()
        .find(|g| g.unit.kind == UnitKind::Steward)
        .map(|g| g.unit.id)
        .unwrap();
    w.issue_ungarrison(P0, town, Some(steward)).unwrap();
    w.kill_unit(w.lookup[&steward]);
    if computer {
        w.diplomacy.conquests.ai_seats.insert(P0);
    }
    // No office is left; the enemy still keeps them in.
    seconds(&mut w, 2);
    if w.lookup.contains_key(&raider) {
        assert!(inside(&w, town, UnitKind::Villager) > 0);
        w.kill_unit(w.lookup[&raider]);
    }
    seconds(&mut w, 40);
    assert_eq!(inside(&w, town, UnitKind::Villager), 0);
}

#[test]
fn a_second_ring_lets_out_whom_the_bell_took_over() {
    let (mut w, town) = setup();
    let ids = villagers(&mut w, 5);
    box_in(&mut w, town, &ids);
    hire(&mut w, town);
    w.issue_town_bell(P0, town).unwrap();
    seconds(&mut w, 30);
    assert_eq!(inside(&w, town, UnitKind::Villager), 5);
    w.issue_town_bell(P0, town).unwrap();
    seconds(&mut w, 1);
    assert_eq!(inside(&w, town, UnitKind::Villager), 0);
}

#[test]
fn a_hired_builder_is_still_hired_after_a_town_bell() {
    let (mut w, town) = setup();
    let site = w
        .insert_building(
            P0,
            BuildingKind::Castle,
            aoe_core::TileRect::from_xywh(100, 100, 4, 4),
            false,
        )
        .unwrap();
    let builder = villagers(&mut w, 1)[0];
    w.issue_construct(P0, &[builder], site).unwrap();
    box_in(&mut w, town, &[builder]);
    // As a Vassal's works sends the builder it hired to shelter.
    let held = &mut w.building_mut(town).unwrap().garrison[0].intent;
    (held.office, held.hired) = (true, true);
    w.issue_town_bell(P0, town).unwrap();
    w.issue_town_bell(P0, town).unwrap();
    assert_eq!(inside(&w, town, UnitKind::Villager), 0);
    assert!(w.economy.dispatch.hired.contains(&builder));
}
