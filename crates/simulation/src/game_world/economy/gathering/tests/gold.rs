//! Gold tiles are never worked out, and each serves at most GOLD_MINERS_PER_TILE miners.
use super::*;
use crate::game_world::economy::GOLD_MINERS_PER_TILE;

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
fn a_villager_past_the_gold_tile_limit_takes_a_free_neighbour() {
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
    // One more villager than the tile admits, spread around the node.
    let offsets = [
        (2, 0),
        (0, 2),
        (0, -2),
        (2, 2),
        (2, -2),
        (-2, 2),
        (-2, -2),
        (0, 4),
    ];
    let mut miners = Vec::new();
    for &(dx, dy) in &offsets[..=GOLD_MINERS_PER_TILE] {
        let at = TileCoord::new(node.tile.x + dx, node.tile.y + dy);
        miners.push(
            world
                .spawn_villager(PlayerId(0), position(at).unwrap())
                .unwrap(),
        );
    }
    for &miner in &miners[..GOLD_MINERS_PER_TILE] {
        world.issue_gather(PlayerId(0), miner, node.id).unwrap();
    }
    let last = miners[GOLD_MINERS_PER_TILE];
    world.issue_gather(PlayerId(0), last, node.id).unwrap();
    assert_ne!(
        world.gather_target(last),
        Some(node.id),
        "a full gold tile must not take another miner"
    );
    assert_eq!(
        world.gather_target(last),
        Some(neighbour.id),
        "the extra miner takes the free gold tile nearby"
    );
}
