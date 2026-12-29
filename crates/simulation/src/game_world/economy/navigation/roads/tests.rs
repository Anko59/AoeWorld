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
fn a_bent_road_is_followed_through_every_turn() {
    let mut roads = Roads::default();
    line(&mut roads, at(10, 20), at(50, 20));
    line(&mut roads, at(50, 20), at(70, 40));
    line(&mut roads, at(70, 40), at(120, 40));
    let way = way(&roads, at(10, 20), at(120, 40), &|_, _| true).unwrap();
    assert_eq!(way.turns, [at(10, 20), at(50, 20), at(70, 40), at(120, 40)]);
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
