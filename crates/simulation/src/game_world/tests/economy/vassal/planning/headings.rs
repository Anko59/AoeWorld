use super::super::road_job::Network;
use super::*;
use aoe_core::{Seed, WorldConfig};

fn pocket(bridge: bool) -> Network {
    let mut avoid = BTreeSet::new();
    for i in 100..=112 {
        for (x, y) in [(i, 100), (i, 112), (100, i), (112, i)] {
            avoid.insert(TileCoord::new(x, y));
        }
    }
    let mut fixed = BTreeMap::new();
    if bridge {
        let a = TileCoord::new(111, 106);
        let b = TileCoord::new(117, 109);
        fixed.extend([(a, (b, 7)), (b, (a, 7))]);
    }
    Network {
        player: PlayerId(0),
        province: None,
        avoid,
        gate_tiles: BTreeSet::new(),
        goals: BTreeSet::from([TileCoord::new(120, 107)]),
        rooted: false,
        out: Vec::new(),
        roads: BTreeSet::new(),
        fixed,
        unroutable: Vec::new(),
        planned_spans: BTreeSet::new(),
        dead: BTreeSet::new(),
    }
}

#[test]
fn a_live_bridge_probe_sees_a_new_foundation_on_remembered_ground() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let mut net = pocket(false);
    let tile = TileCoord::new(105, 106);
    let view = View::new(&w, &mut net, Default::default());
    assert!(view.free(tile));
    assert_eq!(view.building_at(tile), None);
    let reads = view.keep();
    let house = w
        .insert_building(
            net.player,
            BuildingKind::House,
            TileRect::from_xywh(tile.x, tile.y, 2, 2),
            false,
        )
        .unwrap();
    let view = View::new(&w, &mut net, reads);
    assert!(view.free(tile));
    assert_eq!(view.building_at(tile), Some(house));
    assert!(!view.existing(tile));
}

#[test]
fn reusing_tile_expansions_preserves_every_offer_pop_and_traceback() {
    let w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    for bridge in [false, true] {
        let mut a = pocket(bridge);
        let mut b = pocket(bridge);
        let mut one = View::new(&w, &mut a, Default::default());
        let mut many = View::new(&w, &mut b, Default::default());
        let starts = [TileCoord::new(104, 104), TileCoord::new(105, 104)];
        let node = TileRect::from_xywh(104, 105, 2, 2);
        let mut reference = Search::new(&one, &starts, node, 2);
        let mut batched = Search::new(&many, &starts, node, 2);
        let mut done = None;
        for _ in 0..2_000 {
            // With a fresh poll for every pop there is no earlier expansion
            // to reuse, so all four directions are evaluated each time.
            reference.begin_poll();
            let result = reference.step(&mut one);
            assert_eq!(batched.step(&mut many), result);
            assert_eq!(batched.history, reference.history);
            assert_eq!(batched.settled, reference.settled);
            assert_eq!(batched.at, reference.at);
            if result.is_some() {
                done = result;
                break;
            }
        }
        assert_eq!(done, Some(bridge));
        assert_eq!(batched.tiles, reference.tiles);
        assert_eq!(batched.spans, reference.spans);
        assert_eq!(batched.spans.len(), usize::from(bridge));
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
        if !bridge {
            // A whole flood, with several headings per tile. The same
            // arrivals had to be expanded again after a poll boundary.
            assert_eq!(a.dead.len(), 11 * 11);
            assert!(reference.settled > 2 * a.dead.len());
            let (Paths::ByHeading(batch), Paths::ByHeading(single)) =
                (&batched.paths, &reference.paths)
            else {
                panic!("an unweighted search keeps every heading");
            };
            assert!(
                batch
                    .iter()
                    .any(|(tile, seen)| seen.expanded_at < single[tile].expanded_at)
            );
        }
    }
}

#[test]
fn weighted_search_remembers_the_first_parent_even_after_a_cheaper_turn() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    let mut net = pocket(false);
    let view = View::new(&w, &mut net, Default::default());
    let node = TileRect::from_xywh(104, 105, 2, 2);
    let start = TileCoord::new(104, 104);
    let mut search = Search::new(&view, &[start], node, 2);
    let to = TileCoord::new(108, 104);
    search.relax((to, 2), 7, (start, 4), true);
    let before = (search.history, search.heap.len());
    search.relax((to, 0), 2, (TileCoord::new(108, 105), 3), false);
    search.relax((start, 1), 1, (to, 2), false);
    assert_eq!((search.history, search.heap.len()), before);
    let Paths::First(paths) = &search.paths else {
        panic!("this seat uses weighted search");
    };
    assert_eq!(paths[&to], Some(((start, 4), true)));
    assert_eq!(paths[&start], None);
}

#[test]
fn weighted_polls_trace_the_bridge_or_mark_the_whole_pocket_dead() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    for bridge in [false, true] {
        let mut net = pocket(bridge);
        let mut view = View::new(&w, &mut net, Default::default());
        let node = TileRect::from_xywh(104, 105, 2, 2);
        let starts = [TileCoord::new(104, 104), TileCoord::new(105, 104)];
        let mut search = Search::new(&view, &starts, node, 2);
        let result = (0..2_000).find_map(|_| {
            search.begin_poll();
            search.step(&mut view)
        });
        assert_eq!(result, Some(bridge));
        if bridge {
            assert_eq!(
                search.spans,
                [(TileCoord::new(111, 106), TileCoord::new(117, 109))]
            );
            assert!(view.dead.is_empty());
        } else {
            assert_eq!(view.dead.len(), 11 * 11);
            assert_eq!(search.settled, 11 * 11);
        }
    }
}
