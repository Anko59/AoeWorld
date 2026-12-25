use super::{sort_by_u64, tile_key};

#[test]
fn it_sorts_as_the_standard_stable_sort_does() {
    let mut seed = 1_u32;
    for length in [0, 1, 2, 3, 7, 40, 500] {
        for keys in [1_u64, 3, 1_000_000] {
            let items: Vec<(u64, usize)> = (0..length)
                .map(|index| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (u64::from(seed >> 8) % keys, index)
                })
                .collect();
            let mut expected = items.clone();
            expected.sort_by_key(|item| item.0);
            let mut sorted = items;
            sort_by_u64(&mut sorted, |item| item.0);
            assert_eq!(sorted, expected);
            sort_by_u64(&mut sorted, |item| u64::MAX - item.0);
            expected.sort_by_key(|item| std::cmp::Reverse(item.0));
            assert_eq!(sorted, expected);
        }
    }
}

#[test]
fn tile_keys_sort_as_the_tiles_do() {
    let edge = [i32::MIN, -70, -1, 0, 1, 70, i32::MAX];
    let tiles = edge.map(|x| edge.map(|y| (x, y)));
    let tiles = tiles.as_flattened();
    for a in tiles {
        for b in tiles {
            assert_eq!(tile_key(a.0, a.1).cmp(&tile_key(b.0, b.1)), a.cmp(b));
        }
    }
}
