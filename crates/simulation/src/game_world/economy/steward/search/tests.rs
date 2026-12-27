use super::{CANDIDATES, ResourceKind, ResourceNode, rotate_offer};
use aoe_core::TileCoord;

fn gold(x: i32) -> ResourceNode {
    ResourceNode::starting(TileCoord::new(x, 0), ResourceKind::Gold).unwrap()
}

#[test]
fn fresh_probe_rotates_existing_entry_without_testing_cached_paths() {
    let mut queue = vec![gold(1), gold(2), gold(3)];
    let chosen = rotate_offer(&mut queue, Some(gold(2)), Some(gold(1).id), |_| {
        panic!("probe already passed eligibility")
    });
    assert_eq!(chosen, Some(gold(2)));
    assert_eq!(queue, [gold(1), gold(3), gold(2)]);
}

#[test]
fn refused_probe_evicts_oldest_before_selecting_first_surviving_alternative() {
    let mut queue: Vec<_> = (0..CANDIDATES as i32).map(gold).collect();
    let next = gold(CANDIDATES as i32);
    let mut tested = Vec::new();
    let chosen = rotate_offer(&mut queue, Some(next), Some(next.id), |node| {
        tested.push(node);
        node != gold(1)
    });
    assert_eq!(tested, [gold(1), gold(2)]);
    assert_eq!(chosen, Some(gold(2)));
    assert_eq!(queue.len(), CANDIDATES);
    assert_eq!(queue[0], gold(1));
    assert_eq!(queue[CANDIDATES - 2..], [next, gold(2)]);
}

#[test]
fn cached_refusal_is_rechecked_only_as_a_last_resort() {
    for fallback_live in [true, false] {
        let mut queue = vec![gold(1), gold(2)];
        let mut tested = Vec::new();
        let chosen = rotate_offer(&mut queue, None, Some(gold(1).id), |node| {
            tested.push(node);
            fallback_live && node == gold(1)
        });
        assert_eq!(tested, [gold(2), gold(1)]);
        assert_eq!(chosen, fallback_live.then_some(gold(1)));
        assert_eq!(queue[0], if fallback_live { gold(2) } else { gold(1) });
    }
}

#[test]
fn refused_probe_remains_a_fallback_without_rechecking_its_path() {
    let mut queue = vec![gold(1), gold(2)];
    let chosen = rotate_offer(&mut queue, Some(gold(1)), Some(gold(1).id), |node| {
        assert_eq!(node, gold(2));
        false
    });
    assert_eq!(chosen, Some(gold(1)));
    assert_eq!(queue, [gold(2), gold(1)]);
}

#[test]
fn timber_probes_resume_within_a_split_chunk_and_before_leaving_local_trees() {
    use super::expedition::{Stand, probe_stand};
    for stride in [1, aoe_map::CHUNK_TILES] {
        let trees: Vec<_> = (0..5)
            .map(|x| {
                ResourceNode::starting(TileCoord::new(x * stride, 0), ResourceKind::Wood).unwrap()
            })
            .collect();
        let mut seen = Vec::new();
        let mut reachable = |tree: &ResourceNode| {
            seen.push(tree.id);
            Some(tree.id == trees[4].id)
        };
        let mut offset = 0;
        for next in [2, 4] {
            let mut checks = 2;
            let result = probe_stand(&trees[offset..], &mut checks, &mut reachable);
            assert_eq!(result, Stand::Resume(next - offset));
            assert_eq!(checks, 0);
            offset = next;
        }
        let mut checks = 2;
        assert_eq!(
            probe_stand(&trees[offset..], &mut checks, reachable),
            Stand::Found(0)
        );
        assert_eq!(checks, 1);
        assert_eq!(seen, trees.iter().map(|n| n.id).collect::<Vec<_>>());
    }
}

/// A wood across a river took two probes of each meeting, tree after tree.
#[test]
fn trees_an_earlier_answer_covers_cost_no_probe() {
    use super::expedition::{Stand, probe_stand};
    let trees: Vec<_> = (0..40)
        .map(|x| ResourceNode::starting(TileCoord::new(x, 0), ResourceKind::Wood).unwrap())
        .collect();
    let mut checks = 2;
    let result = probe_stand(&trees, &mut checks, |tree| match tree.tile.x {
        0 => Some(false),
        39 => Some(true),
        _ => None,
    });
    assert_eq!((result, checks), (Stand::Found(39), 0));
}

#[test]
fn distant_resume_survives_depletion_before_or_at_the_next_tree() {
    use super::expedition::{resume_stand, tree_key};
    let center = TileCoord::new(0, 0);
    let trees: Vec<_> = (1..=6)
        .map(|x| ResourceNode::starting(TileCoord::new(x, 0), ResourceKind::Wood).unwrap())
        .collect();
    let next = Some(tree_key(&trees[4], center));
    let mut available = trees[1..].to_vec();
    resume_stand(&mut available, center, next);
    assert_eq!(available, trees[4..]);
    let mut available = trees.clone();
    available.remove(4);
    resume_stand(&mut available, center, next);
    assert_eq!(available, trees[5..]);
}

#[test]
fn an_inconclusive_walk_does_not_rule_out_a_clear_ray_on_the_same_ground() {
    use super::expedition::probe_ground;
    use aoe_map::RegionReachability::{Straight, Unknown, Unreachable};
    let mut closed = std::collections::BTreeSet::new();
    let mut probe = |answer| probe_ground(vec![(3, 1)], &mut closed, || answer);
    assert_eq!(probe(Unknown), Some(false));
    assert_eq!(probe(Straight), Some(true));
    assert_eq!(probe(Unreachable), Some(false));
    assert_eq!(probe(Unreachable), None);
}
