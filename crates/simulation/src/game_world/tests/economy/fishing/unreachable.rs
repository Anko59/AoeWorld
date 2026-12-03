use super::steward::{boat_near, domain, fish_near};
use super::*;

/// A ship's approach tries each free work spot around its fish. The spots
/// are adjacent water tiles, so the first exhaustive search that proves one
/// unreachable proves the fish is in another body of water. On the owner's
/// France game six fishing ships retried such fish every few ticks with a
/// full search per spot: 11 searches a retry and about 150M route-search
/// nodes of 380M in 750 ticks.
#[test]
fn a_ship_tries_one_search_for_a_fish_in_another_body_of_water() {
    let mut w = coast();
    let shore = site(&w);
    let (town_center, _king) = domain(&mut w, shore);
    let near = fish_near(&w, town_center);
    let boat = boat_near(&mut w, near, PlayerId(0));
    // A ring of blocked tiles makes the ship's water a pond of its own.
    let at = w.unit(boat).unwrap().position.tile_floor();
    for d in -4..=4 {
        for edge in [
            TileCoord::new(at.x + d, at.y - 4),
            TileCoord::new(at.x + d, at.y + 4),
            TileCoord::new(at.x - 4, at.y + d),
            TileCoord::new(at.x + 4, at.y + d),
        ] {
            w.economy.blocked_tiles.insert(edge);
        }
    }
    let crate::Terrain::Map { generator, .. } = w.terrain() else {
        panic!()
    };
    let fish: Vec<_> = (0..5)
        .flat_map(|y| (0..8).flat_map(move |x| generator.chunk(x, y).unwrap().resources))
        .filter(|n| {
            n.object == ObjectKind::DeepFish
                && (n.tile.x - at.x).abs().max((n.tile.y - at.y).abs()) > 8
        })
        .map(|n| n.tile)
        .collect();
    let searches = |w: &GameWorld| -> u64 {
        w.order_diagnostics
            .demand
            .iter()
            .map(|d| d.route_searches)
            .sum()
    };
    let mut proven = 0;
    for tile in fish {
        let before = searches(&w);
        if w.approach_resource(boat, tile).is_ok() {
            w.issue_stop(PlayerId(0), boat).unwrap();
            continue;
        }
        let spent = searches(&w) - before;
        assert!(
            spent <= 1,
            "{spent} searches for one unreachable fish at {tile:?}"
        );
        proven += 1;
    }
    assert!(
        proven > 0,
        "the coast needs a fish in another body of water"
    );
}
