//! An unwatched trip's drop-off is one a walking villager could reach: a
//! Lumber Camp walled off from the forest earns nothing, however near.
use super::office_mode::{TOWN, camp_world};
use super::*;

/// East of the forest of `camp_world(16, _)`, nearer to it than the Town
/// Center.
const CAMP: TileCoord = TileCoord::new(TOWN.x + 27, TOWN.y);

fn lumber_camp(w: &mut GameWorld) -> EntityId {
    let footprint = aoe_core::TileRect::from_xywh(CAMP.x, CAMP.y, 2, 2);
    w.insert_building(PlayerId(0), BuildingKind::LumberCamp, footprint, true)
        .unwrap()
}

/// A closed wall round the camp and the ring of tiles it is served from.
fn wall_round_camp(w: &mut GameWorld) -> Vec<EntityId> {
    let (x, y) = (CAMP.x, CAMP.y);
    wall_ring(w, (x - 2, y - 2), (x + 3, y + 3))
}

fn wall_ring(
    w: &mut GameWorld,
    (min_x, min_y): (i32, i32),
    (max_x, max_y): (i32, i32),
) -> Vec<EntityId> {
    let mut walls = Vec::new();
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            if x == min_x || x == max_x || y == min_y || y == max_y {
                let footprint = aoe_core::TileRect::from_xywh(x, y, 1, 1);
                walls.push(
                    w.insert_building(PlayerId(0), BuildingKind::StoneWall, footprint, true)
                        .unwrap(),
                );
            }
        }
    }
    walls
}

fn town_center(w: &GameWorld) -> EntityId {
    w.buildings()
        .find(|b| b.kind == BuildingKind::TownCenter)
        .unwrap()
        .id
}

fn wood(w: &GameWorld) -> u32 {
    w.player_economy(PlayerId(0)).unwrap().stockpile.wood
}

#[test]
fn with_only_an_unreachable_camp_no_unwatched_wood_is_banked() {
    let (mut w, _) = camp_world(16, false);
    lumber_camp(&mut w);
    wall_round_camp(&mut w);
    let town = town_center(&w);
    w.remove_building(town);
    let before = wood(&w);
    advance(&mut w, 3_000);
    assert_eq!(wood(&w), before);
}

/// The camp is walled off while trips to it run: each is moved to the Town
/// Center at its next delivery.
#[test]
fn a_running_trip_leaves_a_camp_when_its_way_closes() {
    let (mut w, ids) = camp_world(16, false);
    let town = town_center(&w);
    let camp = lumber_camp(&mut w);
    advance(&mut w, 1_600);
    assert_eq!(w.running_trip_dropoff(ids[0]), Some(camp));
    wall_round_camp(&mut w);
    advance(&mut w, 1_600);
    assert_eq!(w.running_trip_dropoff(ids[0]), Some(town));
}
