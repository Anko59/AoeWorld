use super::{ResourceKind, ResourceNode};
use aoe_core::TileCoord;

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
