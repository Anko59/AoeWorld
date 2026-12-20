//! A loaded game has no terrain steps retained, and the first look of every
//! Steward zone would sample its whole box on its own tick (#1849). The load
//! samples them once, so the first ticks sample nothing more.
use super::*;
use crate::{BuildingKind, LateGameSeat, UnitKind};
use aoe_core::WorldPosition;
use aoe_map::{MapPackage, MapRequest, Ratio};

const SEATS: u16 = 8;
const SIDE: u32 = 640;

fn map() -> GameWorld {
    let request = MapRequest {
        center_latitude_e7: 466_000_000,
        center_longitude_e7: 25_000_000,
        requested_side_meters: u64::from(SIDE) * 2 * 30,
        compression: Ratio::new(30, 1).unwrap(),
        seed: 1,
        ..MapRequest::default()
    };
    let package = MapPackage::new(1, request, Vec::new()).unwrap();
    let mut world = GameWorld::from_map(package).unwrap();
    world.set_limits(crate::WorldLimits::for_match(usize::from(SEATS)));
    world
}

/// One village per seat on a grid, seeded as an AI seat of the owner's late
/// game, with a Steward garrisoned in its main Town Center.
pub(super) fn late_game() -> GameWorld {
    let mut world = map();
    let columns = i32::from(SEATS).isqrt() + 1;
    let cell = SIDE as i32 / columns;
    for index in 0..i32::from(SEATS) {
        let id = PlayerId(index as u16);
        let base = TileCoord::new(
            (index % columns) * cell + cell / 2,
            (index / columns) * cell + cell / 2,
        );
        let spread = (cell / 8).max(8);
        let Some(start) = (0..49).find_map(|step| {
            let start = TileCoord::new(
                base.x + (step % 7 - 3) * spread,
                base.y + (step / 7 - 3) * spread,
            );
            world.initialize_village(id, start).ok().map(|_| start)
        }) else {
            continue;
        };
        let town_center = world
            .buildings()
            .filter(|b| b.player == id && b.kind == BuildingKind::TownCenter)
            .min_by_key(|b| b.id)
            .map(|b| (b.id, b.footprint))
            .unwrap();
        let rect = town_center.1;
        let center = TileCoord::new((rect.min.x + rect.max.x) / 2, (rect.min.y + rect.max.y) / 2);
        let seat = LateGameSeat::owner_ai(index as usize + 1);
        let _ = world.seed_late_game(id, center, &seat);
        let _ = start;
        let tile = (rect.min.y - 1..=rect.max.y)
            .flat_map(|y| (rect.min.x - 1..=rect.max.x).map(move |x| TileCoord::new(x, y)))
            .find(|tile| !rect.contains(*tile) && world.tile_passable(*tile))
            .unwrap();
        let at = WorldPosition::from_tile_center(tile).unwrap();
        let steward = world.spawn_kind(id, UnitKind::Steward, at).unwrap();
        world.issue_garrison(id, steward, town_center.0).unwrap();
    }
    world
}

#[test]
fn a_loaded_game_samples_each_steward_zone_once_before_its_first_tick() {
    let mut saved = late_game();
    for _ in 0..300 {
        saved.advance();
    }
    let (mut loaded, _) = roundtrip(&saved, map());
    let at_load = loaded.retained_zone_ground_chunks();
    assert!(
        at_load > 0,
        "the zones' terrain steps are retained by the load"
    );
    // Every Steward looks within the first 10 seconds: none samples more of its box (walking
    // units' route guides sample elsewhere and are not counted).
    for _ in 0..(10 * u64::from(loaded.config.tick_hz)) {
        loaded.advance();
    }
    assert_eq!(loaded.retained_zone_ground_chunks(), at_load);
}
