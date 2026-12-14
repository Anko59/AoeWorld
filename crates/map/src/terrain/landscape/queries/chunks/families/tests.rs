use super::*;

const KEY: [u8; 32] = [37; 32];
const BIOMES: [Biome; 10] = [
    Biome::Temperate,
    Biome::Boreal,
    Biome::Tropical,
    Biome::Woodland,
    Biome::Savanna,
    Biome::Steppe,
    Biome::Desert,
    Biome::Tundra,
    Biome::Alpine,
    Biome::Polar,
];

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

/// Species seen over a wide area of stands for one class and site.
fn species(class: Option<u8>, site: TreeSite) -> Vec<ResourceVisualFamily> {
    let mut seen = Vec::new();
    for y in -24..24 {
        for x in -24..24 {
            let family = source_tree_family(KEY, 7, class, site, TileCoord::new(x * 16, y * 16));
            if !seen.contains(&family) {
                seen.push(family);
            }
        }
    }
    seen
}

#[test]
fn source_classes_draw_their_own_species_mix() {
    for (class, allowed) in [
        (8, &[F::Conifer, F::Spruce][..]),
        (15, &[F::Conifer, F::Spruce][..]),
        (13, &[F::Broadleaf, F::GreenOak, F::AutumnOak][..]),
        (14, &[F::Birch, F::Conifer][..]),
        (16, &[F::Olive, F::Cypress, F::ItalianPine][..]),
        (18, &[F::Acacia, F::Baobab, F::DryScrub][..]),
        (1, &[F::Jungle, F::Tropical, F::Bamboo][..]),
        (27, &[F::Tropical, F::DeadTree, F::Dragon][..]),
    ] {
        for biome in BIOMES {
            let seen = species(Some(class), site(biome));
            assert!(
                seen.iter().all(|family| allowed.contains(family)),
                "class {class}: {seen:?}"
            );
            assert_eq!(
                seen.len(),
                allowed.len(),
                "class {class} uses its whole mix"
            );
        }
    }
    // Missing classes keep a mix chosen by the coarse biome.
    assert!(species(None, site(Biome::Savanna)).contains(&F::Acacia));
    assert!(species(None, site(Biome::Woodland)).contains(&F::Cypress));
    assert!(species(None, site(Biome::Tropical)).contains(&F::Jungle));
    assert_eq!(species(None, site(Biome::Polar)), vec![F::DeadTree]);
}

#[test]
fn every_selected_species_is_a_tree_with_a_wire_code() {
    for class in (0..=u8::MAX).map(Some).chain([None]) {
        for biome in BIOMES {
            for family in species(class, site(biome)) {
                assert!(family.is_tree(), "{family:?}");
                assert_eq!(F::from_code(family as u8), Some(family));
            }
        }
    }
}

#[test]
fn snow_ground_draws_snowy_species_and_high_ground_drops_broadleaf() {
    let snow = TreeSite {
        material: GroundMaterial::Snow,
        ..site(Biome::Boreal)
    };
    for class in [Some(8), Some(9), Some(13), Some(14), None] {
        for family in species(class, snow) {
            assert!(
                matches!(
                    family,
                    F::SnowPine | F::SnowSpruce | F::SnowOak | F::DeadTree
                ),
                "{family:?}"
            );
        }
    }
    let high = TreeSite {
        height_centimeters: 200_000,
        ..site(Biome::Temperate)
    };
    for family in species(Some(13), high) {
        assert_eq!(family, F::Spruce);
    }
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

#[test]
fn mixed_regions_vary_with_seed_and_key_without_a_checkerboard() {
    let mut first = Vec::new();
    let mut seed_changed = false;
    let mut key_changed = false;
    for seed in [0, 1, 2, 7, 19, 73, 4096, u64::MAX] {
        let mut broadleaf = 0;
        let mut same_neighbors = 0;
        let mut neighbors = 0;
        let mut stands = Vec::new();
        for y in -16..16 {
            for x in -16..16 {
                let family = mixed(KEY, seed, x * 16, y * 16);
                assert!(matches!(family, F::Broadleaf | F::Conifer | F::Birch));
                broadleaf += usize::from(family == F::Broadleaf);
                stands.push(family);
                key_changed |= family != mixed([91; 32], seed, x * 16, y * 16);
            }
        }
        // Model weight is 4 in 10, not an observed botanical proportion.
        assert!(
            (250..=570).contains(&broadleaf),
            "seed {seed}: {broadleaf}/1024"
        );
        if first.is_empty() {
            first = stands;
        } else {
            seed_changed |= first != stands;
        }
        for y in -128..128 {
            for x in -128..128 {
                let family = mixed(KEY, seed, x, y);
                for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                    same_neighbors += usize::from(family == mixed(KEY, seed, nx, ny));
                    neighbors += 1;
                }
            }
        }
        assert!(same_neighbors * 100 >= neighbors * 90);
    }
    assert!(seed_changed);
    assert!(key_changed);
}
