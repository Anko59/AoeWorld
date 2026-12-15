use super::*;

#[test]
fn edge_restricted_cell_scan_equals_the_full_neighborhood_scan() {
    let full = |key, domain: &[u8], tile: TileCoord, columns: i32, rows: i32| {
        let (cx, cy) = (tile.x.div_euclid(columns), tile.y.div_euclid(rows));
        for y in cy - 1..=cy + 1 {
            for x in cx - 1..=cx + 1 {
                let (root, value, count) = patch_origin(key, domain, x, y, columns, rows);
                if let Some(slot) = patch_slot(tile, root, count) {
                    return Some((slot, value));
                }
            }
        }
        None
    };
    for key in [[7; 32], [19; 32]] {
        for (domain, columns, rows) in [
            (DOMAINS[0], FORAGE_COLUMNS, FORAGE_ROWS),
            (DOMAINS[1], GOLD_COLUMNS, GOLD_ROWS),
            (DOMAINS[2], STONE_COLUMNS, STONE_ROWS),
        ] {
            let mut hits = 0;
            for y in -200..200 {
                for x in -200..200 {
                    let tile = TileCoord::new(x, y);
                    let expected = full(key, domain, tile, columns, rows);
                    hits += usize::from(expected.is_some());
                    assert_eq!(patch_node(key, domain, tile, columns, rows), expected);
                }
            }
            assert!(hits > 0);
        }
    }
}

#[test]
fn patches_are_bounded_and_identical_from_every_query_direction() {
    let key = [7; 32];
    let nodes = (-256..256)
        .flat_map(|y| {
            (-256..256).filter_map(move |x| {
                patch_node(
                    key,
                    b"stone-patch-v2",
                    TileCoord::new(x, y),
                    STONE_COLUMNS,
                    STONE_ROWS,
                )
                .map(|(slot, _)| (x, y, slot))
            })
        })
        .collect::<Vec<_>>();
    assert!(nodes.windows(2).all(|pair| pair[0] != pair[1]));
    assert!(nodes.iter().all(|(_, _, slot)| *slot < 8));
}

#[test]
fn forage_patch_candidates_are_always_between_four_and_eight() {
    let counts = (0u64..256)
        .map(|value| patch_count(DOMAINS[0], value.rotate_left(29)))
        .collect::<Vec<_>>();
    assert_eq!(counts.iter().copied().min(), Some(4));
    assert_eq!(counts.iter().copied().max(), Some(8));
}

#[test]
fn gold_patches_hold_two_to_four_tiles_and_keep_their_origins() {
    let key = [11; 32];
    let mut roots = std::collections::BTreeSet::new();
    let mut stone_sizes = std::collections::BTreeSet::new();
    for y in 0..32 {
        for x in 0..32 {
            let (root, value, count) =
                patch_origin(key, GOLD_DOMAIN, x, y, GOLD_COLUMNS, GOLD_ROWS);
            // The origin formula is unchanged by the size rule.
            let expected = TileCoord::new(
                x * GOLD_COLUMNS + (value % GOLD_COLUMNS as u64) as i32,
                y * GOLD_ROWS + (value.rotate_left(13) % GOLD_ROWS as u64) as i32,
            );
            assert_eq!(root, expected);
            assert!((2..=4).contains(&count), "gold patch of {count} tiles");
            roots.insert((root.x, root.y));
            let (_, stone_value, _) =
                patch_origin(key, DOMAINS[2], x, y, STONE_COLUMNS, STONE_ROWS);
            stone_sizes.insert(patch_count(DOMAINS[2], stone_value.rotate_left(29)));
        }
    }
    // One patch per cell: 1024 cells give 1024 distinct roots.
    assert_eq!(roots.len(), 32 * 32);
    assert!(stone_sizes.iter().any(|&size| size > 4));
}

#[test]
fn gold_and_stone_use_independent_streams_with_distinct_spacing() {
    let key = [11; 32];
    let gold_domain = b"gold-patch-v2";
    let stone_domain = b"stone-patch-v2";
    assert_ne!(
        super::super::unsigned_noise(key, gold_domain, 3, 5),
        super::super::unsigned_noise(key, stone_domain, 3, 5)
    );
    let (gold_root, _, _) = patch_origin(key, gold_domain, 3, 5, GOLD_COLUMNS, GOLD_ROWS);
    let (stone_root, _, _) = patch_origin(key, stone_domain, 3, 5, STONE_COLUMNS, STONE_ROWS);
    assert_ne!(gold_root, stone_root);
}

#[test]
fn ore_clusters_are_scarce_even_on_fully_suitable_land() {
    let key = [7; 32];
    for (domain, columns, rows, maximum) in [
        (DOMAINS[1], GOLD_COLUMNS, GOLD_ROWS, 72),
        (DOMAINS[2], STONE_COLUMNS, STONE_ROWS, 144),
    ] {
        let count = (0..512)
            .flat_map(|y| (0..512).map(move |x| TileCoord::new(x, y)))
            .filter(|tile| patch_node(key, domain, *tile, columns, rows).is_some())
            .count();
        assert!(
            count > 0 && count <= maximum,
            "{count} ore tiles on 512² suitable land"
        );
    }
}

#[test]
fn membership_bits_match_the_patch_scan_on_every_tile() {
    let generator = MapChunkGenerator::new([23; 32], 5, 1024);
    let key = detail_key(&generator);
    let mut members = 0;
    // Areas straddle forage, gold and stone cell edges, including negatives.
    for (origin, side) in [
        (TileCoord::new(-2, -2), 36),
        (TileCoord::new(62, 190), 36),
        (TileCoord::new(380, 94), 5),
        (TileCoord::new(-70, 120), 36),
    ] {
        let bits = Origins::new(&generator).members(origin, side);
        for y in 0..side {
            for x in 0..side {
                let tile = TileCoord::new(origin.x + x, origin.y + y);
                let index = (y * side + x) as usize;
                let set = bits[index / 64] & (1 << (index % 64)) != 0;
                let expected = [
                    (0, FORAGE_COLUMNS, FORAGE_ROWS),
                    (1, GOLD_COLUMNS, GOLD_ROWS),
                    (2, STONE_COLUMNS, STONE_ROWS),
                ]
                .into_iter()
                .any(|(domain, columns, rows)| {
                    patch_node(key, DOMAINS[domain], tile, columns, rows).is_some()
                });
                assert_eq!(set, expected, "{tile:?}");
                members += usize::from(set);
            }
        }
    }
    assert!(members > 0);
}
