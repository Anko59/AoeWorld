use super::*;

#[test]
fn rejected_shift_bridge_keeps_full_construction_queue_and_resources() {
    let (mut world, worker) = setup();
    fixture::survey(&mut world, PlayerId(0), TileCoord::new(14, 20), 3);
    let house = world
        .issue_build(
            PlayerId(0),
            &[worker],
            BuildingKind::House,
            TileCoord::new(14, 20),
            false,
        )
        .unwrap();
    world.economy.builders.get_mut(&worker).unwrap().queue = vec![house; 2_048];
    let before = world.canonical_hash();
    assert_eq!(
        world.issue_build_bridge(
            PlayerId(0),
            &[worker],
            TileCoord::new(29, 20),
            TileCoord::new(34, 20),
            true
        ),
        Err(EconomyError::OrderTooLarge)
    );
    assert_eq!(world.canonical_hash(), before);
}
