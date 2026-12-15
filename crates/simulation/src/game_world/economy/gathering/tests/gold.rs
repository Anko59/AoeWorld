//! Gold tiles are never worked out, and each serves at most two miners.
use super::*;

#[test]
fn a_gold_tile_keeps_its_amount_after_many_gathers() {
    let (mut world, node) = replacement::cleared_work_area(ResourceKind::Gold);
    world.initialize_village(PlayerId(0), node.tile).unwrap();
    let villager = world
        .spawn_villager(
            PlayerId(0),
            position(TileCoord::new(node.tile.x - 5, node.tile.y)).unwrap(),
        )
        .unwrap();
    world.issue_gather(PlayerId(0), villager, node.id).unwrap();
    let before = world.player_economy(PlayerId(0)).unwrap().stockpile.gold;
    for _ in 0..2_000 {
        world.advance();
    }
    let gathered = world.player_economy(PlayerId(0)).unwrap().stockpile.gold - before;
    assert!(gathered > 0, "the miner must actually gather gold");
    assert_eq!(
        world.resource_remaining(node.id),
        Some(node.initial_amount),
        "gold never depletes: {gathered} gathered"
    );
}

#[test]
fn stone_still_depletes_when_gathered() {
    let (mut world, node) = replacement::cleared_work_area(ResourceKind::Stone);
    world.initialize_village(PlayerId(0), node.tile).unwrap();
    let villager = world
        .spawn_villager(
            PlayerId(0),
            position(TileCoord::new(node.tile.x - 5, node.tile.y)).unwrap(),
        )
        .unwrap();
    world.issue_gather(PlayerId(0), villager, node.id).unwrap();
    for _ in 0..2_000 {
        world.advance();
    }
    assert!(
        world
            .resource_remaining(node.id)
            .is_some_and(|left| left < node.initial_amount),
        "stone must keep depleting"
    );
}

#[test]
fn a_third_villager_on_a_full_gold_tile_takes_a_free_neighbour() {
    let (mut world, node) = replacement::cleared_work_area(ResourceKind::Gold);
    let neighbour = ResourceNode::starting(
        TileCoord::new(node.tile.x - 4, node.tile.y),
        ResourceKind::Gold,
    )
    .unwrap();
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        unreachable!()
    };
    overlay
        .insert_starting_resource(generator, neighbour)
        .unwrap();
    let mut miners = Vec::new();
    for at in [
        TileCoord::new(node.tile.x + 2, node.tile.y),
        TileCoord::new(node.tile.x, node.tile.y + 2),
        TileCoord::new(node.tile.x, node.tile.y - 2),
    ] {
        miners.push(
            world
                .spawn_villager(PlayerId(0), position(at).unwrap())
                .unwrap(),
        );
    }
    for &miner in &miners[..2] {
        world.issue_gather(PlayerId(0), miner, node.id).unwrap();
    }
    let third = miners[2];
    world.issue_gather(PlayerId(0), third, node.id).unwrap();
    assert_ne!(
        world.gather_target(third),
        Some(node.id),
        "a full gold tile must not take a third miner"
    );
    assert_eq!(
        world.gather_target(third),
        Some(neighbour.id),
        "the third miner takes the free gold tile nearby"
    );
}
