use super::*;

#[test]
fn horizontal_runs_match_eight_way_flood_in_a_partial_chunk() {
    use super::super::neighbors;
    let size = (29, 27);
    let wood = ResourceKind::Wood;
    let mut block = Block {
        kinds: [Some(wood); PATCH_CELLS],
        patch: [u32::MAX; PATCH_CELLS],
    };
    let mut remaining = BTreeSet::new();
    for y in 0..size.1 {
        for x in 0..size.0 {
            let at = TileCoord::new(x, y);
            if (x * 23 + y * 17 + x * y) % 13 < 7 || y == 8 || x == 27 {
                remaining.insert(at);
            } else {
                block.kinds[super::super::ground::chunk_index(at)] = None;
            }
        }
    }
    let mut index = 0;
    while let Some(seed) = remaining.pop_first() {
        let mut expected = vec![seed];
        let mut cursor = 0;
        while let Some(&next) = expected.get(cursor) {
            cursor += 1;
            expected.extend(neighbors(next).filter(|tile| remaining.remove(tile)));
        }
        let mut actual = vec![];
        let mut seams = vec![];
        block.flood(seed, wood, index, size, &mut actual, &mut seams);
        assert!(seams.is_empty());
        actual.sort_unstable();
        expected.sort_unstable();
        assert_eq!(actual, expected);
        for at in actual {
            assert_eq!(block.patch[super::super::ground::chunk_index(at)], index);
        }
        index += 1;
    }
}
