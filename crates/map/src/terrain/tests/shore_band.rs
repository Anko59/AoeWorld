//! Shore band between shaped water and land: walkable beach or river bank on
//! land, shallow water on the lake/ocean side. Band widths are modelling
//! choices, not observed geography.
use super::shoreline::{WIDTH, coast, composed, wet};
use super::*;
use crate::MovementOutcome;

fn lake(key: u8) -> MapChunkGenerator {
    coast(key, &|sx, sy| {
        (
            0,
            if (12..=17).contains(&sx) && (12..=16).contains(&sy) {
                100
            } else {
                0
            },
        )
    })
}

#[test]
fn units_walk_the_beach_around_a_lake_and_never_through_it() {
    let generator = lake(51);
    let tiles = composed(&generator);
    // A beach tile on the west shore of the lake row y = 112.
    let shore_x = (0..WIDTH)
        .find(|x| wet(&tiles, *x, 112))
        .expect("west shore")
        - 1;
    let origin = TileCoord::new(shore_x, 112);
    assert_eq!(
        generator
            .tile_at(origin)
            .map(|tile| (tile.material, tile.passable)),
        Some((GroundMaterial::Sand, true))
    );
    let east_shore = (0..WIDTH)
        .rev()
        .find(|x| wet(&tiles, *x, 112))
        .expect("east shore")
        + 1;
    let destination = TileCoord::new(east_shore, 112);
    let MovementOutcome::Path(path) = crate::find_path(&generator, origin, destination, 65_536)
    else {
        panic!("no walkable route around the lake");
    };
    assert!(
        path.tiles.len() as i32 > east_shore - shore_x,
        "route went around"
    );
    for tile in &path.tiles {
        assert!(
            !wet(&tiles, tile.x, tile.y),
            "route crossed water at {tile:?}"
        );
    }
    let middle = TileCoord::new(116, 112);
    assert!(matches!(
        crate::find_path(&generator, origin, middle, 4_096),
        MovementOutcome::InvalidDestination | MovementOutcome::Unreachable
    ));
}
