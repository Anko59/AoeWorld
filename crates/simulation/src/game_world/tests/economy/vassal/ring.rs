//! The ring wall never shuts the village in (#1063).
use super::*;
use crate::game_world::terrain_fixtures::{build, trees};
use std::collections::BTreeSet;

const OWNER: PlayerId = PlayerId(0);
/// The ring of the default fortification.
const RADIUS: i32 = crate::VASSAL_RADIUS * 7 / 10;

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(tile(x, y)).unwrap()
}

/// The ring line round `center` but for three tiles in the middle of each
/// side, as strips to block, and those twelve openings.
fn narrow_sides(center: TileCoord) -> (Vec<TileRect>, BTreeSet<TileCoord>) {
    let (low_x, high_x) = (center.x - RADIUS, center.x + RADIUS);
    let (low_y, high_y) = (center.y - RADIUS, center.y + RADIUS);
    let mut strips = Vec::new();
    let mut openings = BTreeSet::new();
    for y in [low_y, high_y] {
        strips.push(TileRect::from_xywh(low_x, y, RADIUS - 1, 1));
        strips.push(TileRect::from_xywh(center.x + 2, y, RADIUS - 1, 1));
        openings.extend((-1..=1).map(|n| tile(center.x + n, y)));
    }
    for x in [low_x, high_x] {
        strips.push(TileRect::from_xywh(x, low_y + 1, 1, RADIUS - 2));
        strips.push(TileRect::from_xywh(x, center.y + 2, 1, RADIUS - 2));
        openings.extend((-1..=1).map(|n| tile(x, center.y + n)));
    }
    (strips, openings)
}

/// The tiles of the planned walls and gates.
fn barrier_tiles(w: &mut GameWorld, v: EntityId) -> BTreeSet<TileCoord> {
    w.vassal_fortification(v)
        .into_iter()
        .filter(|(kind, _)| kind.is_barrier())
        .flat_map(|(_, r)| {
            (r.min.y..r.max.y).flat_map(move |y| (r.min.x..r.max.x).map(move |x| tile(x, y)))
        })
        .collect()
}

fn walks(w: &GameWorld, from: TileCoord, to: TileCoord) -> bool {
    let bucket = aoe_map::LandBucket::for_radius(UnitKind::Villager.collision_radius()).unwrap();
    w.land_reachable(OWNER, bucket, from, to).unwrap()
}

#[test]
fn a_ring_through_forest_with_narrow_openings_leaves_a_way() {
    let mut fixture = build("forest");
    let w = &mut fixture.world;
    let center = tile(128, 128);
    let (strips, openings) = narrow_sides(center);
    // The map's own wood stands on a part of the line already.
    for strip in strips {
        for y in strip.min.y..strip.max.y {
            for x in strip.min.x..strip.max.x {
                if w.tile_passable(tile(x, y)) {
                    trees(w, TileRect::from_xywh(x, y, 1, 1));
                }
            }
        }
    }
    w.place_town_center(OWNER, tile(116, 110)).unwrap();
    // Advance through the game so the starting scout updates its sight and wakes.
    for age in [crate::Tech::FeudalAge, crate::Tech::CastleAge] {
        w.complete_research(OWNER, age, &mut Vec::new());
    }
    let p = w.economy.players.get_mut(&OWNER).unwrap();
    assert_eq!(p.age, Age::Castle);
    p.stockpile = Stockpile {
        food: 10_000,
        wood: 10_000,
        gold: 10_000,
        stone: 10_000,
    };
    let castle = w
        .insert_building(
            OWNER,
            BuildingKind::Castle,
            TileRect::from_xywh(126, 126, 4, 4),
            true,
        )
        .unwrap();
    let v = w.spawn_kind(OWNER, UnitKind::Vassal, at(125, 128)).unwrap();
    w.issue_garrison(OWNER, v, castle).unwrap();
    advance(w, 2);
    w.issue_vassal_settings(OWNER, v, crate::VassalSettings::new(50, 0, 50))
        .unwrap();
    let walls = barrier_tiles(w, v);
    assert_eq!(walls.intersection(&openings).count(), 9, "one way, no more");
    for &wall in &walls {
        trees(w, TileRect::from_xywh(wall.x, wall.y, 1, 1));
    }
    let (inside, outside) = (tile(128, 140), tile(128, 230));
    assert!(walks(w, inside, outside), "a villager gets out");
    assert!(walks(w, outside, tile(125, 128)), "and back to the castle");
}

#[test]
fn no_wall_is_founded_before_the_gates_of_its_side_stand() {
    let (mut w, v, _) = setup();
    w.set_fog_disabled(true);
    w.issue_vassal_settings(OWNER, v, crate::VassalSettings::new(50, 0, 50))
        .unwrap();
    for i in 0..8 {
        w.spawn_villager(OWNER, at(88 + i, 96)).unwrap();
    }
    for _ in 0..2_000 {
        advance(&mut w, 20);
        if w.buildings().any(|b| b.kind.is_wall()) {
            let wall = w.buildings().find(|b| b.kind.is_wall()).unwrap();
            let at = wall.footprint.min;
            let row = (at.y - 92).abs() == RADIUS;
            let gates: Vec<_> = w
                .buildings()
                .filter(|b| b.kind.is_gate())
                .filter(|b| {
                    let gate = b.footprint.min;
                    if row { gate.y == at.y } else { gate.x == at.x }
                })
                .collect();
            assert_eq!(gates.len(), 3, "the wall at {at:?}");
            assert!(gates.iter().all(|b| b.is_complete()));
            return;
        }
    }
    panic!("no wall was founded: {:?}", w.vassal_status(v));
}
