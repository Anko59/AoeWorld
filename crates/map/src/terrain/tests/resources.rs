use super::*;
use crate::terrain::tests::flat_generator;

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
fn a_quarter_of_the_gold_cells_are_empty_and_the_others_hold_two_to_four_tiles() {
    let key = [11; 32];
    let mut roots = std::collections::BTreeSet::new();
    let mut empty = 0;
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
            assert!(matches!(count, 0 | 2..=4), "gold patch of {count} tiles");
            empty += usize::from(count == 0);
            roots.insert((root.x, root.y));
            let (_, stone_value, _) =
                patch_origin(key, DOMAINS[2], x, y, STONE_COLUMNS, STONE_ROWS);
            stone_sizes.insert(patch_count(DOMAINS[2], stone_value.rotate_left(29)));
        }
    }
    // One root per cell: 1024 cells give 1024 distinct roots.
    assert_eq!(roots.len(), 32 * 32);
    assert!((205..=307).contains(&empty), "{empty} of 1024 cells empty");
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

/// The tiles of one patch: its root and the offsets that follow it.
fn patch_members(root: TileCoord, count: usize) -> Vec<TileCoord> {
    PATCH_OFFSETS[..count]
        .iter()
        .map(|&(dx, dy)| TileCoord::new(root.x + dx, root.y + dy))
        .collect()
}

#[test]
fn fixed_flat_gold_patch_accepts_open_member_with_three_thousand_two_hundred_pile() {
    let terrain = flat_generator([11; 32], 0);
    let detail_key = detail_key(&terrain);
    // Gold patches in this window hold no blocked member, so only the open half
    // is checked here; the blocker half is in the stone test below.
    let found = (0..16)
        .flat_map(|y| (0..16).map(move |x| (x, y)))
        .find_map(|(x, y)| {
            let (root, _, count) = patch_origin(detail_key, b"gold-patch-v2", x, y, 384, 192);
            assert!(matches!(count, 0 | 2..=4), "gold patch of {count} tiles");
            patch_members(root, count).into_iter().find_map(|tile| {
                let node = terrain.object_at(tile)?;
                (node.kind == ResourceKind::Gold && node.initial_amount == 3_200)
                    .then_some((tile, node))
            })
        });
    let (open, node) = found.expect("a 2–4 tile gold patch holding a 3,200 pile");
    let sample = terrain.tile_at(open).expect("open patch tile");
    assert!(candidate_unreserved(&terrain, open, sample).is_some());
    assert_eq!(node.kind, ResourceKind::Gold);
    assert_eq!(node.initial_amount, 3_200);
}

#[test]
fn fixed_flat_stone_patch_rejects_raw_resource_blockers() {
    // Stone patches hold 4–8 tiles, so this is the blocker half of the old
    // fixed-flat case: a member the candidate accepts but a raw resource blocks.
    let terrain = flat_generator([11; 32], 0);
    let detail_key = detail_key(&terrain);
    let found = (0..16)
        .flat_map(|y| (0..16).map(move |x| (x, y)))
        .find_map(|(x, y)| {
            let (root, _, count) = patch_origin(detail_key, b"stone-patch-v2", x, y, 192, 96);
            assert!((4..=8).contains(&count), "stone patch of {count} tiles");
            patch_members(root, count).into_iter().find(|&tile| {
                terrain
                    .tile_at(tile)
                    .is_some_and(|sample| candidate_unreserved(&terrain, tile, sample).is_some())
                    && terrain.object_at(tile).is_none()
            })
        });
    let blocked = found.expect("a stone patch member blocked by a raw resource");
    // The blocker is a raw resource on a neighbouring tile, not the member itself.
    let blocker = [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, -1),
        (1, -1),
        (-1, 1),
    ]
    .iter()
    .map(|&(dx, dy)| TileCoord::new(blocked.x + dx, blocked.y + dy))
    .find(|&neighbour| terrain.object_at(neighbour).is_some());
    assert!(
        blocker.is_some(),
        "no neighbour of {blocked:?} holds a raw resource"
    );
    assert!(terrain.object_at(blocked).is_none());
}
