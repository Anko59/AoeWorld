use super::*;
use aoe_core::{AnimalKind, PlayerId, Seed, TileCoord, WorldConfig};

fn world() -> GameWorld {
    GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap()
}

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn acquisition_matches_a_full_scan_including_ties_and_cell_edges() {
    let mut w = world();
    // Lower player ID beats lower unit ID, then lower unit ID wins.
    let other = w.spawn_villager(PlayerId(1), at(105, 104)).unwrap();
    let winner = w.spawn_villager(PlayerId(0), at(103, 104)).unwrap();
    w.spawn_villager(PlayerId(0), at(104, 103)).unwrap();
    w.spawn_unit(PlayerId(1), at(104, 106)).unwrap();
    w.spawn_villager(PlayerId(1), at(90, 90)).unwrap();
    let dead = w.spawn_villager(PlayerId(1), at(104, 104)).unwrap();
    let index = w.lookup[&dead];
    w.units[index].state.hp = 0;
    w.kill_unit(index);
    let id = w.spawn_animal(AnimalKind::Wolf, at(104, 104)).unwrap();
    let mut animal = w.wildlife.animals[&id];
    let mut neighbours = Neighbours::default();
    neighbours.load(&w.wildlife, cell(animal.state.position));
    assert!(other < winner);
    assert_eq!(neighbours.nearest(&animal), Some(winner));
    for y in 87..=119 {
        for x in 87..=119 {
            let at = at(x, y);
            animal.state.position = at;
            animal.home = at;
            let (cx, cy) = cell(at);
            neighbours.load(&w.wildlife, (cx, cy));
            let pairs = w
                .units()
                .filter(|u| {
                    let (ux, uy) = cell(u.position);
                    u.hp > 0 && ux.abs_diff(cx) <= 1 && uy.abs_diff(cy) <= 1
                })
                .count();
            assert_eq!(neighbours.live, pairs);
            for (kind, tiles) in [
                (AnimalKind::Wolf, 6),
                (AnimalKind::Sheep, 2),
                (AnimalKind::Deer, 2),
            ] {
                animal.state.kind = kind;
                let expected = w
                    .units()
                    .filter(|u| {
                        u.hp > 0 && (kind != AnimalKind::Wolf || u.kind == UnitKind::Villager)
                    })
                    .map(|u| (distance(at, u.position), u.player, u.id))
                    .filter(|&(gap, _, _)| gap <= radius(tiles))
                    .min()
                    .map(|(_, _, id)| id);
                assert_eq!(neighbours.nearest(&animal), expected, "{kind:?} at {at:?}");
            }
        }
    }
}

#[test]
fn herd_grazes_together_within_home_range_at_any_worker_count() {
    let play = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut w = world();
                w.spawn_unit(PlayerId(0), at(95, 100)).unwrap();
                let herd =
                    [100, 101].map(|x| w.spawn_animal(AnimalKind::Deer, at(x, 100)).unwrap());
                w.register_herd(AnimalKind::Deer, &herd);
                let mut moved = [false; 2];
                for _ in 0..60 * w.config.tick_hz {
                    w.advance();
                    let positions = herd.map(|id| w.animal(id).unwrap().position);
                    for (i, p) in positions.into_iter().enumerate() {
                        let home = w.wildlife.animals[&herd[i]].home;
                        moved[i] |= p != home;
                        assert!(distance(p, home) <= radius(4));
                    }
                    assert!(distance(positions[0], positions[1]) <= radius(3));
                }
                assert_eq!(moved, [true, true]);
                assert!(w.wildlife_graze_steps() >= 10);
                let mut hash = blake3::Hasher::new();
                w.wildlife.update_hash(&mut hash);
                (hash.finalize(), w.wildlife_graze_steps())
            })
    };
    assert_eq!(play(1), play(4));
}

#[test]
fn snapshot_resumes_a_grazing_walk_and_its_counter() {
    let mut w = world();
    w.spawn_unit(PlayerId(0), at(95, 100)).unwrap();
    let deer = w.spawn_animal(AnimalKind::Deer, at(100, 100)).unwrap();
    for _ in 0..15 * w.config.tick_hz {
        w.advance();
        if w.wildlife.animals[&deer].graze.is_some() {
            break;
        }
    }
    assert!(w.wildlife.animals[&deer].graze.is_some());
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    for _ in 0..20 {
        w.advance();
        restored.advance();
        assert_eq!(w.animal(deer), restored.animal(deer));
        assert_eq!(w.wildlife_graze_steps(), restored.wildlife_graze_steps());
    }
}
