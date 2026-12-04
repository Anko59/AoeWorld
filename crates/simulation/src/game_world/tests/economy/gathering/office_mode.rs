//! Office mode, first slice (#1370 B2a): a woodcutter no person watches
//! delivers at its trip rate. Like the 11-25 experiment (#978): 20 villagers
//! cut a forest 4, 8 or 16 tiles from their Town Center for 6,000 ticks,
//! once under a person's view and once out of it.
use super::*;
use crate::HumanView;
use crate::game_world::tests::far_orders::wide_world;

const TOWN: TileCoord = TileCoord::new(200, 200);
const VILLAGERS: i32 = 20;

/// Wood banked and return routes asked for in `ticks` with the forest `distance`
/// tiles east of the Town Center; a person at seat 1 looks at the camp when
/// `watched`, else far away.
fn camp(distance: i32, watched: bool, ticks: u32) -> (u32, u64) {
    let mut w = wide_world();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    w.set_unwatched_trips(true);
    w.place_town_center(player, TOWN).unwrap();
    let east = TOWN.x + 4 + distance;
    let mut trees = Vec::new();
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for x in east..east + 4 {
            for y in TOWN.y - 8..TOWN.y + 12 {
                let node =
                    ResourceNode::starting(TileCoord::new(x, y), ResourceKind::Wood).unwrap();
                overlay.insert_starting_resource(generator, node).unwrap();
                trees.push(node);
            }
        }
    }
    w.prepare_navigation(&|| false).unwrap();
    for n in 0..VILLAGERS {
        let at = TileCoord::new(TOWN.x + 4 + n % 4, TOWN.y - 6 + n / 4 * 4);
        let id = w
            .spawn_villager(player, WorldPosition::from_tile_center(at).unwrap())
            .unwrap();
        // The first column is the forest edge facing the Town Center.
        let tree = trees[n as usize];
        w.issue_gather(player, id, tree.id).unwrap();
    }
    w.set_human_seats(&[PlayerId(1)]);
    let look = if watched {
        TOWN
    } else {
        TileCoord::new(2_000, 2_000)
    };
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(look.x - 16, look.y - 16, 64, 36),
        unit_zoom: true,
    }]);
    let before = w.gather_work().return_routes;
    for _ in 0..ticks {
        w.advance();
    }
    let wood = w.player_economy(player).unwrap().stockpile.wood;
    (wood, w.gather_work().return_routes - before)
}

#[test]
fn an_unwatched_camp_banks_the_watched_wood_within_fifteen_percent() {
    for distance in [4, 8, 16] {
        let (watched, _) = camp(distance, true, 6_000);
        let (unwatched, _) = camp(distance, false, 6_000);
        assert!(
            watched > 0,
            "{distance} tiles: the watched camp banked nothing"
        );
        let gap = (f64::from(unwatched) - f64::from(watched)) / f64::from(watched);
        assert!(
            gap.abs() <= 0.15,
            "{distance} tiles: unwatched {unwatched} against watched {watched} ({:+.1}%)",
            gap * 100.0
        );
    }
}

#[test]
fn an_unwatched_woodcutter_asks_for_no_route_once_its_trips_are_banked() {
    let (_, watched) = camp(8, true, 6_000);
    let (_, unwatched) = camp(8, false, 6_000);
    assert!(
        watched > 2 * VILLAGERS as u64,
        "watched return routes: {watched}"
    );
    assert!(
        unwatched <= VILLAGERS as u64,
        "return routes: unwatched {unwatched} against watched {watched}"
    );
}
