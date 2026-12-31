//! Timing of the places of a large realm, with the helpers to build one. It
//! uses only what the code had before the cell index: copied over `places.rs`
//! there, it times the old count.
use super::*;
use aoe_core::{Seed, WorldConfig};
use std::time::Instant;

pub(super) const ME: PlayerId = PlayerId(0);

pub(super) fn point(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

pub(super) fn build(
    w: &mut GameWorld,
    player: PlayerId,
    kind: BuildingKind,
    x: i32,
    y: i32,
) -> EntityId {
    let rules = kind.rules();
    let ground = TileRect::from_xywh(x, y, rules.side, rules.depth);
    w.insert_building(player, kind, ground, true).unwrap()
}

/// A new unit of `ME`, put straight into `building` as a load does it.
pub(super) fn enter(w: &mut GameWorld, kind: UnitKind, building: EntityId) -> EntityId {
    let at = w.building(building).unwrap().footprint.min;
    let id = w.spawn_kind(ME, kind, point(at.x - 1, at.y - 1)).unwrap();
    assert!(w.shelter_restored(id, building, Default::default()));
    id
}

/// A realm the size of the one that fell to 3.1 ticks/s (#1587). Uses only
/// what the code had before the cell index, to time both. Run without debug
/// assertions, which compare every count with a walk of all the shelters.
#[test]
#[ignore = "an on-demand timing of the places of a large realm"]
fn time_the_places_of_a_large_realm() {
    let mut w = GameWorld::new(WorldConfig::new(2048, 2048, Seed(7)).unwrap()).unwrap();
    // 300 Town Centers 48 tiles apart, each with a Steward.
    let mut stewards = Vec::new();
    let mut shelters = Vec::new();
    for i in 0..300 {
        let (x, y) = (64 + 48 * (i % 20), 64 + 48 * (i / 20));
        let town = build(&mut w, ME, BuildingKind::TownCenter, x, y);
        stewards.push(enter(&mut w, UnitKind::Steward, town));
        shelters.push(town);
    }
    for i in 0..250 {
        let (x, y) = (80 + 48 * (i % 20), 64 + 48 * (i / 20));
        shelters.push(build(&mut w, ME, BuildingKind::Castle, x, y));
    }
    for i in 0..700 {
        let (x, y) = (64 + 24 * (i % 40), 88 + 48 * (i / 40));
        shelters.push(build(&mut w, ME, BuildingKind::Keep, x, y));
    }
    for &shelter in shelters.iter().step_by(2) {
        for _ in 0..4 {
            enter(&mut w, UnitKind::Villager, shelter);
        }
    }
    let ticks = w.config().tick_hz;
    advance(&mut w, ticks);
    let start = Instant::now();
    let mut places = 0;
    for _ in 0..10 {
        places = stewards.iter().map(|&s| w.steward_places(s)).sum::<usize>();
    }
    println!(
        "3000 counts of places: {:?}, {places} taken",
        start.elapsed()
    );
    let start = Instant::now();
    advance(&mut w, 120);
    println!("120 ticks: {:?}", start.elapsed());
}
