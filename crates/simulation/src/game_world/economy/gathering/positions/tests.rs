use super::*;

const GENERATION: usize = 4096;

fn points() -> Arc<Positions> {
    Arc::new(Positions {
        inner: Vec::new(),
        outer: Vec::new(),
        contact_tiles: Vec::new(),
        constrained: false,
    })
}

fn key(i: usize) -> Key {
    (0, i as i32, 0)
}

#[test]
fn perimeters_in_use_survive_a_full_generation() {
    let mut cache = Generations::default();
    for i in 0..GENERATION {
        cache.insert(key(i), points());
    }
    // The rollover keeps the full generation as the previous one.
    cache.insert(key(GENERATION), points());
    assert_eq!(cache.current.len(), 1);
    assert!(cache.get(&key(7)).is_some(), "a used perimeter moves back");
    for i in GENERATION + 1..2 * GENERATION {
        cache.insert(key(i), points());
    }
    // A second rollover drops only what nobody asked for since.
    assert!(cache.get(&key(7)).is_some());
    assert!(cache.get(&key(8)).is_none());
    assert!(cache.current.len() + cache.previous.len() <= 2 * GENERATION);
    cache.invalidate(aoe_core::TileRect::from_xywh(7, 0, 1, 1));
    assert!(cache.get(&key(7)).is_none(), "ground edits reach both");
}

#[test]
fn edits_forget_every_kind_within_two_tiles_in_both_generations() {
    let patch = aoe_core::TileRect::from_xywh(31, 31, 2, 1);
    let wall = aoe_core::TileRect::from_xywh(30, 0, 1, 1024);
    let mut cache = Generations::default();
    let mut expected = Entries::new();
    for y in 27..36 {
        for x in 27..36 {
            for kind in [0, 17, u16::MAX] {
                let key = (y, x, kind);
                let generation = if (x + y) % 2 == 0 {
                    &mut cache.current
                } else {
                    &mut cache.previous
                };
                let original = points();
                generation.insert(key, Arc::clone(&original));
                expected.insert(key, original);
            }
        }
    }
    for area in [patch, wall] {
        cache.invalidate(area);
        expected.retain(|&(y, x, _), _| {
            x + 2 < area.min.x || y + 2 < area.min.y || x - 2 >= area.max.x || y - 2 >= area.max.y
        });
        assert_eq!(cache.current.len() + cache.previous.len(), expected.len());
        for (key, original) in &expected {
            let kept = cache.current.get(key).or_else(|| cache.previous.get(key));
            assert!(kept.is_some_and(|p| Arc::ptr_eq(p, original)));
        }
    }
}
