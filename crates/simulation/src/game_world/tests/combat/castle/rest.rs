//! Resting healers wake on wounds and movement, including within one bucket.
use super::*;

fn pair(sleep: bool) -> GameWorld {
    let mut w = castle();
    w.set_work_sleep(sleep);
    w
}

fn tick(on: &mut GameWorld, off: &mut GameWorld, n: u32) {
    assert_eq!(on.advance(), off.advance(), "healing changes at {n}");
    assert_eq!(
        on.canonical_hash_hex(),
        off.canonical_hash_hex(),
        "healing hash at {n}"
    );
}

#[test]
fn a_wounded_friend_entering_healing_range_within_one_bucket_wakes_monks() {
    let (mut on, mut off) = (pair(true), pair(false));
    let mut patient = None;
    for w in [&mut on, &mut off] {
        w.spawn_kind(PlayerId(0), UnitKind::Monk, at(100, 100))
            .unwrap();
        let id = w.spawn_villager(PlayerId(0), at(107, 100)).unwrap();
        w.units[w.lookup[&id]].state.hp -= 8;
        patient = Some(id);
    }
    for n in 0..500 {
        if n == 40 {
            for w in [&mut on, &mut off] {
                w.issue_move(patient.unwrap(), at(101, 100)).unwrap();
            }
        }
        tick(&mut on, &mut off, n);
    }
    let u = on.unit(patient.unwrap()).unwrap();
    assert_eq!(u.hp, u.max_hp);
}
