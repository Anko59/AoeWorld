use super::{HIGH, IdMap};
use aoe_core::EntityId;
use std::collections::BTreeMap;

/// A fixed sequence of random numbers (xorshift).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// An id below `spread`, or now and then one of the far, sparse ids.
    fn id(&mut self, spread: u32) -> EntityId {
        let r = self.next();
        let far = if (r >> 48).is_multiple_of(32) {
            HIGH
        } else {
            0
        };
        EntityId(((r >> 8) as u32 % spread) | far)
    }
}

type Pair = (IdMap<u64>, BTreeMap<EntityId, u64>);

fn change((a, b): &mut Pair, id: EntityId, step: u64, r: u64) {
    match r % 12 {
        0..=4 => assert_eq!(a.insert(id, step), b.insert(id, step)),
        5 | 6 => assert_eq!(a.remove(&id), b.remove(&id)),
        7 => {
            *a.entry(id).or_insert(step) += 3;
            *b.entry(id).or_insert(step) += 3;
        }
        8 => {
            assert_eq!(a.get_mut(&id).is_some(), b.get_mut(&id).is_some());
            a.get_mut(&id).into_iter().for_each(|v| *v += 7);
            b.get_mut(&id).into_iter().for_each(|v| *v += 7);
        }
        9 if step.is_multiple_of(5) => assert_eq!(a.pop_first(), b.pop_first()),
        10 if step.is_multiple_of(40) => {
            a.retain(|id, v| !(u64::from(id.0) + *v).is_multiple_of(3));
            b.retain(|id, v| !(u64::from(id.0) + *v).is_multiple_of(3));
        }
        11 if step.is_multiple_of(300) => {
            a.clear();
            b.clear();
        }
        _ => {}
    }
}

fn compare((a, b): &Pair, id: EntityId) {
    assert_eq!((a.len(), a.get(&id)), (b.len(), b.get(&id)));
    assert_eq!(a.contains_key(&id), b.contains_key(&id));
    assert_eq!(a.range(id..).next(), b.range(id..).next());
    assert_eq!(a.range(..id).next_back(), b.range(..id).next_back());
    assert_eq!(a.first_key_value(), b.first_key_value());
}

fn compare_walks((a, b): &mut Pair, id: EntityId, to: EntityId, random: &mut Random) {
    assert!(a.iter().eq(b.iter()) && a.iter().rev().eq(b.iter().rev()));
    assert!(a.iter_mut().eq(b.iter_mut()));
    assert!(a.clone().into_iter().eq(b.clone()));
    let (mut x, mut y) = (a.iter(), b.iter());
    while x.len() > 0 {
        if random.next().is_multiple_of(2) {
            assert_eq!(x.next(), y.next());
        } else {
            assert_eq!(x.next_back(), y.next_back());
        }
    }
    assert!(y.next().is_none());
    if id <= to {
        assert!(a.range(id..=to).eq(b.range(id..=to)));
        assert!(a.range(id..to).rev().eq(b.range(id..to).rev()));
    }
}

/// Crowded, ordinary and nearly empty pages.
#[test]
fn it_answers_as_an_ordered_map_does_whatever_is_done_to_it() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for spread in [70, 5_000, 400_000].repeat(4) {
        let mut pair = Pair::default();
        for step in 0..600 {
            let id = random.id(spread);
            let kind = random.next();
            change(&mut pair, id, step, kind);
            compare(&pair, id);
            if step.is_multiple_of(16) {
                let to = random.id(spread);
                compare_walks(&mut pair, id, to, &mut random);
            }
        }
    }
}

#[test]
fn it_is_saved_as_an_ordered_map_is() {
    let pairs = [(3, 1), (70, 2), (9_000, 3), (HIGH + 1, 4)].map(|(id, v)| (EntityId(id), v));
    let map = IdMap::from(pairs);
    let saved = postcard::to_allocvec(&map).unwrap();
    let ordered = BTreeMap::from(pairs);
    assert_eq!(saved, postcard::to_allocvec(&ordered).unwrap());
    assert_eq!(postcard::from_bytes::<IdMap<i32>>(&saved).unwrap(), map);
}

#[test]
fn parallel_filter_preserves_id_order_across_empty_pages_and_herd_animals() {
    let mut map = IdMap::new();
    for n in (0..4096_u32).rev() {
        let id = EntityId(if n % 17 == 0 { HIGH + n } else { n * 19 });
        map.insert(id, n);
    }
    let keep = |id, &value: &u32| (value % 3 == 2).then_some((id, value));
    let expected = map
        .iter()
        .filter_map(|(&id, n)| keep(id, n))
        .collect::<Vec<_>>();
    assert_eq!(map.par_filter_map(keep), expected);
}

#[test]
fn the_storage_census_includes_empty_allocated_pages_and_sparse_high_ids() {
    let mut ids = IdMap::new();
    assert_eq!(ids.storage_bytes(), 0);
    ids.insert(EntityId(83), [0u64; 16]);
    let allocated = ids.storage_bytes();
    assert!(allocated >= size_of::<super::Block<[u64; 16]>>() + 128);
    ids.remove(&EntityId(83));
    assert_eq!(ids.storage_bytes(), allocated);
    ids.insert(EntityId(HIGH), [0u64; 16]);
    assert!(ids.storage_bytes() >= allocated + 128);
}

#[test]
fn a_large_record_starts_alone_and_an_abandoned_page_releases_its_buffer() {
    type Record = [u64; 40];
    let mut ids = IdMap::<Record>::new();
    ids.insert(EntityId(5), [5; 40]);
    assert_eq!(ids.page(EntityId(5)).unwrap().0.items.capacity(), 1);
    ids.entry(EntityId(6)).or_insert([6; 40]);
    assert_eq!(ids.page(EntityId(5)).unwrap().0.items.capacity(), 2);
    for id in 0..64 {
        ids.insert(EntityId(id), [id as u64; 40]);
    }
    let full = ids.storage_bytes();
    ids.clear();
    assert_eq!(ids.storage_bytes(), full, "bulk clear is for reuse");
    ids.insert(EntityId(7), [7; 40]);
    assert_eq!(ids.remove(&EntityId(7)), Some([7; 40]));
    let empty = ids.storage_bytes();
    assert!(full - empty >= 64 * size_of::<Record>());
    for id in 0..64 {
        ids.entry(EntityId(id)).or_insert([id as u64; 40]);
    }
    ids.retain(|id, _| id.0 == 23);
    assert_eq!(ids.get(&EntityId(23)), Some(&[23; 40]));
    ids.retain(|_, _| false);
    assert!(ids.is_empty());
    assert_eq!(ids.storage_bytes(), empty);
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_sparse_filter_counts_only_the_entries_that_can_be_shared() {
    let mut ids = IdMap::new();
    for block in 0..32 {
        ids.insert(EntityId(block * 4096), 0);
    }
    ids.clear();
    for n in 0..1500 {
        ids.insert(EntityId(n * 7), n);
        ids.insert(EntityId(HIGH + n), n);
    }
    let here = std::thread::current().id();
    let seen = ids.par_filter_map(|id, _| {
        assert_eq!(std::thread::current().id(), here);
        Some(id)
    });
    assert!(seen.into_iter().eq(ids.iter().map(|(&id, _)| id)));
}
