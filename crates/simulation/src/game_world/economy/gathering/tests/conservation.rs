use super::*;
use crate::civilisation::{CivilisationRules, GatherSource};

#[test]
fn harvest_yield_takes_less_from_the_node_and_keeps_fractional_progress_on_restore() {
    let (mut world, node) = resource_mainland();
    let player = PlayerId(0);
    let source = GatherSource::Resource(ResourceKind::Wood);
    let mut profile = CivilisationRules::new(1);
    profile.set_gather_yield(source, 11_500);
    world.set_civilisation_rules(player, profile).unwrap();

    let original = world.resource_remaining(node.id).unwrap();
    let task = GatherTask::new(node.id, node.tile, node.kind, None);
    assert_eq!(
        world.harvest_task(player, UnitKind::Villager, &task, original, 13, &mut |_| {
            true
        }),
        Some((13, original - 11))
    );
    let snapshot = world.snapshot([0; 32]).unwrap();
    let bytes = postcard::to_allocvec(&snapshot).unwrap();
    let snapshot = postcard::from_bytes(&bytes).unwrap();
    let (mut restored, _) = resource_mainland();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.canonical_hash(), world.canonical_hash());
    let remaining = original - 11;
    assert_eq!(
        restored.harvest_task(player, UnitKind::Villager, &task, remaining, 1, &mut |_| {
            false
        }),
        None
    );
    assert_eq!(restored.canonical_hash(), world.canonical_hash());
    assert_eq!(
        restored.harvest_task(player, UnitKind::Villager, &task, remaining, 1, &mut |_| {
            true
        }),
        Some((1, remaining - 1))
    );

    assert_eq!(
        restored.civilisation_gather_yield(player, GatherSource::Resource(ResourceKind::Stone)),
        10_000
    );
}
