use super::*;

const KEY: [u8; 32] = [37; 32];
fn site(biome: Biome) -> TreeSite {
    TreeSite {
        biome,
        material: GroundMaterial::TemperateGrass,
        height_centimeters: 0,
    }
}

fn mixed(key: [u8; 32], seed: u64, x: i32, y: i32) -> ResourceVisualFamily {
    source_tree_family(
        key,
        seed,
        Some(9),
        site(Biome::Temperate),
        TileCoord::new(x, y),
    )
}

#[test]
fn mixed_stands_are_euclidean_correlated_and_order_independent_at_signed_extremes() {
    // Every full stand has one family, including either side of zero. Cell
    // origins below safely admit all offsets without saturating/wrapping.
    for origin in [i32::MIN, -32, -16, 0, 16, i32::MAX - 15] {
        for other in [i32::MIN, -16, 0, i32::MAX - 15] {
            for seed in [0, 1, 73, u64::MAX] {
                let expected = mixed(KEY, seed, origin, other);
                for y in 0..16 {
                    for x in 0..16 {
                        assert_eq!(mixed(KEY, seed, origin + x, other + y), expected);
                    }
                }
            }
        }
    }
    let points: Vec<_> = (-65..=65)
        .map(|x| TileCoord::new(x, x * 3 - 7))
        .chain([
            TileCoord::new(i32::MIN, i32::MAX),
            TileCoord::new(i32::MAX, i32::MIN),
        ])
        .collect();
    for seed in [0, 1, 73, u64::MAX] {
        let forward: Vec<_> = points.iter().map(|p| mixed(KEY, seed, p.x, p.y)).collect();
        let mut reverse: Vec<_> = points
            .iter()
            .rev()
            .map(|p| mixed(KEY, seed, p.x, p.y))
            .collect();
        reverse.reverse();
        assert_eq!(forward, reverse);
        let partitioned: Vec<_> = points
            .chunks(32)
            .flat_map(|chunk| chunk.iter().map(|p| mixed(KEY, seed, p.x, p.y)))
            .collect();
        assert_eq!(forward, partitioned);
    }
}
