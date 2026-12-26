use super::*;

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

fn line(roads: &mut Roads, from: TileCoord, to: TileCoord) {
    let (dx, dy) = ((to.x - from.x).signum(), (to.y - from.y).signum());
    let mut tile = from;
    roads.insert(tile);
    while tile != to {
        tile = at(tile.x + dx, tile.y + dy);
        roads.insert(tile);
    }
}

fn way(
    roads: &Roads,
    from: TileCoord,
    to: TileCoord,
    clear: &dyn Fn(TileCoord, TileCoord) -> bool,
) -> Option<RoadWay> {
    RoadSearch {
        roads,
        from,
        to,
        clear,
    }
    .way(straight_cost(from, to))
    .0
}

#[test]
fn a_slanting_road_is_found_at_the_first_attempt() {
    // It clips the corner of a cell every eight tiles.
    let mut roads = Roads::default();
    line(&mut roads, at(3, 0), at(200, 197));
    let search = RoadSearch {
        roads: &roads,
        from: at(3, 0),
        to: at(200, 197),
        clear: &|_, _| true,
    };
    let walk = straight_cost(search.from, search.to);
    let chain = search.chain(walk, &BTreeSet::new(), &mut 0).unwrap();
    assert!(search.tiles(&chain, &mut 0).is_ok());
    let (way, work) = search.way(walk);
    assert_eq!(way.unwrap().turns, [at(3, 0), at(200, 197)]);
    // Each patch and each tile once.
    assert!(work < 300, "{work}");
}

#[test]
fn a_road_beside_the_way_is_taken_and_one_too_far_aside_is_not() {
    let mut roads = Roads::default();
    line(&mut roads, at(10, 20), at(110, 20));
    let near = way(&roads, at(10, 26), at(110, 26), &|_, _| true).unwrap();
    let (first, last) = (near.turns[0], near.turns[near.turns.len() - 1]);
    assert_eq!((first.y, last.y), (20, 20));
    // It is joined and left on the slant, not square to the way.
    assert!((14..=18).contains(&first.x), "{near:?}");
    assert!((102..=106).contains(&last.x), "{near:?}");
    assert_eq!(near.cost, road_cost(straight_cost(first, last)));
    assert!(way(&roads, at(10, 90), at(110, 90), &|_, _| true).is_none());
}

#[test]
fn a_bent_road_is_followed_through_every_turn() {
    let mut roads = Roads::default();
    line(&mut roads, at(10, 20), at(50, 20));
    line(&mut roads, at(50, 20), at(70, 40));
    line(&mut roads, at(70, 40), at(120, 40));
    let way = way(&roads, at(10, 20), at(120, 40), &|_, _| true).unwrap();
    assert_eq!(way.turns, [at(10, 20), at(50, 20), at(70, 40), at(120, 40)]);
}

#[test]
fn a_closed_road_sends_the_march_by_the_other_one() {
    let mut roads = Roads::default();
    line(&mut roads, at(10, 20), at(110, 20));
    line(&mut roads, at(10, 32), at(110, 32));
    let (from, to) = (at(10, 24), at(110, 24));
    assert_eq!(way(&roads, from, to, &|_, _| true).unwrap().turns[0].y, 20);
    let wall = |a: TileCoord, b: TileCoord| !(a.y < 26 && a.x.max(b.x) == 60);
    assert_eq!(way(&roads, from, to, &wall).unwrap().turns[0].y, 32);
}

#[test]
fn a_removed_tile_opens_a_gap_and_a_new_one_closes_it() {
    let mut roads = Roads::default();
    line(&mut roads, at(10, 20), at(110, 20));
    let (from, to) = (at(10, 20), at(110, 20));
    let whole = way(&roads, from, to, &|_, _| true).unwrap();
    assert_eq!(whole.turns, [from, to]);
    roads.remove(&at(60, 20));
    assert_ne!(way(&roads, from, to, &|_, _| true), Some(whole.clone()));
    roads.insert(at(60, 20));
    assert_eq!(way(&roads, from, to, &|_, _| true), Some(whole));
}

#[test]
fn the_road_index_lists_only_populated_cells_and_forgets_the_last_tile() {
    let mut roads = Roads::default();
    let cells = |roads: &Roads| {
        roads
            .cells(at(31, 31), 10 * 1024, |_, _| true)
            .collect::<Vec<_>>()
    };
    assert!(roads.insert(at(31, 31)));
    assert!(!roads.insert(at(30, 30)));
    assert!(!roads.insert(at(8, 24)));
    assert!(roads.insert(at(32, 32)));
    assert!(roads.insert(at(4096, 32)));
    assert!(roads.insert(at(32, 4096)));
    assert_eq!(cells(&roads), [at(1, 3), at(3, 3), at(4, 4)]);
    assert_eq!(roads.patches(at(3, 3))[0].links.len(), 1);
    roads.remove(&at(32, 32));
    assert!(roads.patches(at(3, 3))[0].links.is_empty());
    roads.remove(&at(31, 31));
    assert_eq!(cells(&roads), [at(1, 3), at(3, 3)]);
    roads.remove(&at(30, 30));
    assert_eq!(cells(&roads), [at(1, 3)]);
    roads.remove(&at(8, 24));
    assert!(cells(&roads).is_empty());
    assert!(roads.insert(at(31, 31)));
    assert!(roads.insert(at(32, 32)));
    assert_eq!(roads.patches(at(3, 3))[0].links.len(), 1);
}

#[test]
fn local_entries_match_the_whole_network_including_ties_and_a_blocked_crossing() {
    let mut roads = Roads::default();
    for y in [16, 32] {
        line(&mut roads, at(0, y), at(240, y));
    }
    let (from, to) = (at(10, 24), at(66, 24));
    let walk = straight_cost(from, to);
    let local = |roads: &Roads| {
        roads.local_starts(from, walk, |corner, side| {
            within(from, to, walk, corner, side)
        })
    };
    let ask = |roads: &Roads, closed: bool| {
        RoadSearch {
            roads,
            from,
            to,
            clear: &|a, b| !closed || a.y != 16 || a.x.max(b.x) != 40,
        }
        .way(walk)
    };
    assert!(local(&roads).is_none());
    let open = ask(&roads, false);
    let blocked = ask(&roads, true);
    assert_eq!(open.0.as_ref().unwrap().turns[0].y, 16);
    assert_eq!(blocked.0.as_ref().unwrap().turns[0].y, 32);

    // Enough isolated roads for the area index to be the cheaper start.
    // The local entrances still lead into the two full networks.
    for i in 0..512 {
        roads.insert(at(512 + 24 * (i % 32), 512 + 24 * (i / 32)));
    }
    let entries = local(&roads).unwrap();
    assert_eq!(entries.len(), 2);
    // Both rows enter the first two areas. The third area, at x = 64,
    // is still possible on the upper row, which spans the origin's y.
    let mut counts = entries.values().map(Vec::len).collect::<Vec<_>>();
    counts.sort_unstable();
    assert_eq!(counts, [8, 12]);
    assert_eq!(ask(&roads, false), open);
    assert_eq!(ask(&roads, true), blocked);
}

#[test]
fn distant_broken_roads_cost_no_patch_visits_until_the_gaps_close() {
    // All these roads are close enough for a walker who could stay at road
    // speed to the goal. None comes close to paying for its own approach.
    let mut roads = Roads::default();
    let (from, to) = (at(0, 0), at(4096, 0));
    for x in (256..3072).step_by(32) {
        line(&mut roads, at(x, 100), at(x + 15, 100));
    }
    let ask = |roads: &Roads| {
        RoadSearch {
            roads,
            from,
            to,
            clear: &|_, _| true,
        }
        .way(straight_cost(from, to))
    };
    assert!(roads_near(&roads, from, to, 1));
    assert_eq!(ask(&roads), (None, 0));
    // Join the same cells. The far end now makes the detour worthwhile.
    line(&mut roads, at(256, 100), at(3071, 100));
    let road = ask(&roads).0.expect("connected road");
    assert_eq!(road.turns, [at(256, 100), at(3071, 100)]);
    for x in (256..3072).step_by(32) {
        for gap in x + 16..x + 32 {
            roads.remove(&at(gap, 100));
        }
    }
    assert_eq!(ask(&roads), (None, 0));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn cold_and_shared_road_choices_and_charges_agree_across_workers() {
    use rayon::prelude::*;

    let run = |threads, reverse| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        let mut roads = Roads::default();
        for y in [16, 48, 80] {
            if reverse {
                line(&mut roads, at(240, 96 - y), at(8, 96 - y));
            } else {
                line(&mut roads, at(8, y), at(240, y));
            }
        }
        let ask = |roads: &Roads| {
            pool.install(|| {
                (0..48)
                    .into_par_iter()
                    .map(|i| {
                        let (from, to) = (at(2, 20 + i), at(250, 68 - i));
                        RoadSearch {
                            roads,
                            from,
                            to,
                            clear: &|_, _| true,
                        }
                        .way(straight_cost(from, to))
                    })
                    .collect::<Vec<_>>()
            })
        };
        let cold = ask(&roads);
        assert!(cold.iter().all(|(way, work)| way.is_some() && *work > 0));
        assert_eq!(cold, ask(&roads));
        line(&mut roads, at(120, 16), at(120, 80));
        (cold, ask(&roads))
    };
    let serial = run(1, false);
    assert_eq!(serial, run(6, false));
    assert_eq!(serial, run(6, true));
}

#[test]
fn the_chosen_patch_exit_matches_an_exhaustive_search_of_every_network() {
    let mut roads = Roads::default();
    for y in [4, 36, 68] {
        line(&mut roads, at(8, y), at(88, y));
    }
    line(&mut roads, at(56, 36), at(76, 56));
    line(&mut roads, at(24, 68), at(24, 80));

    // All-pairs distances on the actual links. No bounding boxes, spatial
    // filter, queue or heuristic. Symmetric roads give equal-cost exits.
    let mut patches = std::collections::BTreeMap::new();
    for x in 0..12 {
        for y in 0..11 {
            let cell = at(x, y);
            for (i, patch) in (0u8..).zip(roads.patches(cell)) {
                patches.insert((cell, i), patch);
            }
        }
    }
    let keys: Vec<_> = patches.keys().copied().collect();
    let mut distances = vec![vec![u64::MAX; keys.len()]; keys.len()];
    for (i, key) in keys.iter().enumerate() {
        distances[i][i] = 0;
        for &(next, length) in &patches[key].links {
            distances[i][keys.binary_search(&next).unwrap()] = road_cost(u64::from(length));
        }
    }
    for k in 0..keys.len() {
        let via = distances[k].clone();
        for row in &mut distances {
            let cost = row[k];
            for (value, &rest) in row.iter_mut().zip(&via) {
                *value = (*value).min(cost.saturating_add(rest));
            }
        }
    }
    for from in [at(0, 20), at(14, 52), at(104, 8), at(8, 84)] {
        for to in [at(100, 20), at(80, 52), at(0, 36), at(80, 76)] {
            let direct = straight_cost(from, to);
            for walk in [direct.saturating_sub(2048), direct, direct * 2] {
                let mut expected = None;
                for (i, entry) in keys.iter().enumerate() {
                    let approach = straight_cost(from, patches[entry].at);
                    for (j, exit) in keys.iter().enumerate() {
                        let cost = approach.saturating_add(distances[i][j]);
                        let left = straight_cost(patches[exit].at, to);
                        if cost.saturating_add(left) < walk {
                            let score = (cost + left, cost + road_cost(left), cost, *exit);
                            expected =
                                Some(expected.map_or(score, |old| std::cmp::min(old, score)));
                        }
                    }
                }
                let search = RoadSearch {
                    roads: &roads,
                    from,
                    to,
                    clear: &|_, _| true,
                };
                let got = search.chain(walk, &BTreeSet::new(), &mut 0);
                assert_eq!(
                    got.as_ref().and_then(|path| path.last().copied()),
                    expected.map(|score| score.3),
                    "{from:?} to {to:?} under {walk}"
                );
            }
        }
    }
}
