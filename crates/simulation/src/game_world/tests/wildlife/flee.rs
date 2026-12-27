use super::*;

#[test]
fn hunter_closes_after_the_first_arrow_spooks_the_deer() {
    let mut w = world();
    let hunter = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let deer = w.spawn_animal(AnimalKind::Deer, at(104, 100)).unwrap();
    w.issue_hunt(PlayerId(0), &[hunter], deer).unwrap();
    // Two arrows: each is drawn and flies before it hurts.
    for _ in 0..160 {
        if w.animal(deer).unwrap().hp == 0 {
            break;
        }
        w.advance();
    }
    assert_eq!(w.animal(deer).unwrap().hp, 0);
    assert_eq!(w.animal(deer).unwrap().position, at(106, 100));
    assert!(w.unit(hunter).unwrap().position.x > at(100, 100).x);
}

#[test]
fn hunting_and_boar_luring_replay_at_one_and_four_workers() {
    let play = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let mut w = world();
                let worker = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
                let deer = w.spawn_animal(AnimalKind::Deer, at(103, 100)).unwrap();
                let boar = w.spawn_animal(AnimalKind::Boar, at(108, 100)).unwrap();
                w.issue_hunt(PlayerId(0), &[worker], deer).unwrap();
                (0..200)
                    .map(|tick| {
                        if tick == 60 {
                            w.issue_hunt(PlayerId(0), &[worker], boar).unwrap();
                        }
                        w.advance();
                        w.canonical_hash()
                    })
                    .collect::<Vec<_>>()
            })
    };
    assert_eq!(play(1), play(4));
}
