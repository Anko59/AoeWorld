//! Water depth classes by distance from land, and coherent ground where the
//! potential-vegetation source has no class. Reaches are modelling choices.
use super::shoreline::{at, coast, composed};
use super::*;

fn big_lake(key: u8) -> MapChunkGenerator {
    big_water(key, WaterKind::Lake)
}

fn big_water(key: u8, kind: WaterKind) -> MapChunkGenerator {
    coast(key, &|sx, sy| {
        let coverage = if (6..=26).contains(&sx) && (6..=26).contains(&sy) {
            100
        } else {
            0
        };
        match kind {
            WaterKind::Ocean => (coverage, 0),
            WaterKind::Lake => (0, coverage),
            _ => unreachable!("open-water fixture"),
        }
    })
}

#[test]
fn point_queries_agree_with_chunks_on_every_depth_class() {
    let generator = big_lake(63);
    let tiles = composed(&generator);
    let mut classes = std::collections::BTreeSet::new();
    for (x, y) in (30..230)
        .map(|x| (x, 128))
        .chain((30..230).map(|y| (97, y)))
    {
        let point = generator
            .landscape_point_with_cancel(TileCoord::new(x, y), &|| false)
            .expect("point query")
            .expect("inside the map");
        let chunk = at(&tiles, x, y).expect("tile").terrain;
        assert_eq!(
            (point.tile.terrain.water, point.tile.terrain.material),
            (chunk.water, chunk.material),
            "point and chunk disagree at {x},{y}"
        );
        classes.insert(chunk.material as u8);
    }
    for material in [
        GroundMaterial::Shore,
        GroundMaterial::Water,
        GroundMaterial::DeepWater,
    ] {
        assert!(classes.contains(&(material as u8)), "{material:?} sampled");
    }
}
