//! One compiled sort for many kinds of list. Each type given to the standard
//! sort, or collected into a tree, gets its own copy of it: 4 to 9 KB of the
//! browser's download. Lists sorted once a frame or less come here instead.

/// Sorts by `key`; items with the same key keep their order.
pub fn sort_by_u64<T>(items: &mut [T], key: impl Fn(&T) -> u64) {
    let mut order: Vec<(u64, u32)> = items.iter().map(&key).zip(0..).collect();
    if !arrange(&mut order) {
        return;
    }
    for start in 0..items.len() {
        // `order[at].1` is where the item that belongs at `at` lies.
        let mut at = start;
        loop {
            let from = std::mem::replace(&mut order[at].1, at as u32) as usize;
            if from == start || from == at {
                break;
            }
            items.swap(at, from);
            at = from;
        }
    }
}

/// A tile as a key that sorts by x, then y.
pub fn tile_key(x: i32, y: i32) -> u64 {
    let unsigned = |value: i32| u64::from(value.cast_unsigned() ^ (1 << 31));
    (unsigned(x) << 32) | unsigned(y)
}

/// Whether anything had to move.
#[inline(never)]
fn arrange(order: &mut [(u64, u32)]) -> bool {
    let moves = !order.is_sorted();
    if moves {
        order.sort();
    }
    moves
}

#[cfg(test)]
mod tests;
