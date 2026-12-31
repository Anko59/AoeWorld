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
