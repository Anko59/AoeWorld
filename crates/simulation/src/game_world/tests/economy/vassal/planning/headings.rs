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
