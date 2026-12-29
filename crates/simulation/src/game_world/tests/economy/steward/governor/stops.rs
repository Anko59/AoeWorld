//! A Governor whose work waits says for what: on its card at once, in the messages after a while.
use super::*;

const TOWN: BuildingKind = BuildingKind::TownCenter;

#[test]
fn a_town_ordered_behind_a_wall_is_founded_on_the_open_side() {
    let (mut w, first) = world_with_provinces([21, 22]);
    let governor = governor_at(&mut w, first);
    let at = TileCoord::new(60, 170);
    fixture::survey(&mut w, P0, at, 40);
    let (left, top, right, bottom) = (57, 167, 68, 178);
    for x in left..=right {
        for y in top..=bottom {
            if x == left || x == right || y == top || y == bottom {
                let tile = TileRect::from_xywh(x, y, 1, 1);
                w.insert_building(P0, BuildingKind::StoneWall, tile, true)
                    .unwrap();
            }
        }
    }
    w.issue_governor_order(P0, governor, GovernorOrder::FoundTown(at))
        .unwrap();
    let hz = tick_hz(&w);
    advance(&mut w, 10 * hz);
    let town = w
        .player_buildings_of(P0, TOWN)
        .find(|b| !b.is_complete())
        .expect("the ground beside the wall is free and in reach");
    let min = town.footprint.min;
    assert!(
        min.x > right || min.x + 4 <= left || min.y > bottom || min.y + 4 <= top,
        "{min:?}"
    );
    assert!(w.economy.builders.assigned_count(town.id) > 0);
}

#[test]
fn reserve_allows_the_players_town_but_not_an_automatic_council_request() {
    let (mut w, first) = world_with_provinces([21, 22]);
    let governor = governor_at(&mut w, first);
    let at = TileCoord::new(60, 170);
    fixture::survey(&mut w, P0, at, 40);
    let hz = tick_hz(&w);
    let towns = |w: &GameWorld| w.player_buildings_of(P0, TOWN).count();
    let before = towns(&w);
    w.issue_manager_reserve(P0, Some(100)).unwrap();
    w.with_manager_funds(|w| w.issue_governor_order(P0, governor, GovernorOrder::FoundTown(at)))
        .unwrap();
    advance(&mut w, 10 * hz);
    assert_eq!(towns(&w), before);
    w.issue_governor_order(P0, governor, GovernorOrder::FoundTown(at))
        .unwrap();
    advance(&mut w, 10 * hz);
    assert_eq!(towns(&w), before + 1);
}
