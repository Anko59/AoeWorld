//! Glades and paths belong to large forests only, and keep them crossable.
use super::*;

#[test]
fn groves_and_forests_below_the_large_radius_are_solid() {
    groves_and_forests_below_the_large_radius_are_solid_on(&SEEDS);
}

fn groves_and_forests_below_the_large_radius_are_solid_on(seeds: &[u64]) {
    // Up to wildness 500 no forest reaches the large radius: no glade, no
    // trail, and a caller corridor clears nothing either.
    for &seed in seeds {
        let p = patches(seed);
        for wildness in [FOREST_MIN_WILDNESS - 1, 500] {
            let f = fixture(p, 768, |_, _| FOREST, |_, _| wildness);
            assert!(f.metrics.area > 20_000, "fixture must contain stands");
            assert_eq!((f.metrics.glades, f.metrics.trails), (0, 0));
            let forests = f.samples.iter().any(|s| s.stand == Stand::Forest);
            assert_eq!(forests, wildness == 500, "seed={seed} wildness={wildness}");
            let corridor = Input {
                corridor: true,
                ..FOREST
            };
            let crossed = fixture(p, 768, |_, _| corridor, |_, _| wildness);
            assert!(crossed.samples == f.samples);
            // Solid: open ground enclosed by canopy is an accident of two
            // overlapping lobes, never a cleared interior.
            let canopy: Vec<bool> = f.samples.iter().map(|s| s.zone != Zone::Exterior).collect();
            let (open, _) = components(&canopy, f.size, false, false);
            let enclosed: usize = open.iter().sum::<usize>() - open.iter().max().unwrap();
            assert!(
                enclosed * 200 <= f.metrics.area,
                "seed={seed} enclosed={enclosed}"
            );
        }
    }
}

#[test]
fn most_forested_country_stays_connected_open_ground_on_all16_seeds() {
    most_forested_country_stays_connected_open_ground(&SEEDS);
}

#[test]
fn most_forested_country_stays_connected_open_ground_on_two_seeds() {
    most_forested_country_stays_connected_open_ground(&QUICK_SEEDS);
}

fn most_forested_country_stays_connected_open_ground(seeds: &[u64]) {
    // Five cells a side; connectivity is judged on the inner three, because a
    // pocket at the fixture border may be joined to the rest outside it.
    let (size, margin) = (960usize, 192usize);
    for &seed in seeds {
        let p = patches(seed);
        let f = fixture(p, size, |_, _| FOREST, |_, _| 1000);
        assert!(f.metrics.open * 100 >= 40 * size * size, "seed={seed}");
        let canopy: Vec<bool> = f.samples.iter().map(|s| s.zone != Zone::Exterior).collect();
        let (sizes, label) = components(&canopy, size, false, false);
        let main = (0..sizes.len()).max_by_key(|i| sizes[*i]).unwrap();
        let (mut open, mut joined) = (0usize, 0usize);
        for y in margin..size - margin {
            for x in margin..size - margin {
                open += usize::from(!canopy[y * size + x]);
                joined += usize::from(label[y * size + x] == main);
            }
        }
        // Trails, hub glades and glade links join the pockets between merged
        // forests into one four-connected region of open ground; the rest is
        // small natural pockets sealed between overlapping lobes.
        assert!(
            joined * 100 >= open * 98,
            "seed={seed} open={open} joined={joined}"
        );
        // Every large forest is crossed: its hub is open ground of that region.
        for cy in 1..=2 {
            for cx in 1..=2 {
                let node = p.node(cx, cy);
                // The tile whose warped coordinates are nearest the node.
                let tile = p.node_tile(cx, cy);
                let warped = p.warped(tile.0, tile.1);
                assert!((warped.0 - node.0).abs() <= 2 && (warped.1 - node.1).abs() <= 2);
                let index = (tile.1 + 128) as usize * size + (tile.0 + 128) as usize;
                assert_ne!(
                    f.samples[index].opening,
                    Opening::None,
                    "seed={seed} hub {cx},{cy}"
                );
                assert_eq!(label[index], main, "seed={seed} hub {cx},{cy}");
            }
        }
    }
}

#[test]
fn groves_and_forests_below_the_large_radius_are_solid_on_two_seeds() {
    groves_and_forests_below_the_large_radius_are_solid_on(&QUICK_SEEDS);
}
