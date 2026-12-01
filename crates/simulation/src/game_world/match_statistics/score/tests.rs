use super::*;
use aoe_core::{Seed, TileCoord, TileRect, WorldConfig, WorldPosition};

#[test]
fn the_live_score_gives_armies_research_housing_and_resources_separate_points() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let player = PlayerId(0);
    world
        .initialize_village(player, TileCoord::new(96, 101))
        .unwrap();
    let score = |world: &GameWorld| world.player_scores(std::iter::once(player))[&player];
    let [military, economy, technology, society] = score(&world);
    assert!(economy > 0 && society > 0);
    assert_eq!(technology, 0);

    let position = WorldPosition::from_tile_center(TileCoord::new(110, 110)).unwrap();
    world.spawn_militia(player, position).unwrap();
    let [army, _, _, _] = score(&world);
    assert!(army > military);
    assert_eq!(score(&world), [army, economy, 0, society]);

    let bank = world.economy.players.get_mut(&player).unwrap();
    bank.stockpile.wood += 100;
    bank.researched |= Tech::Loom.bit();
    let [_, _, researched, _] = score(&world);
    assert!(researched > 0);
    assert_eq!(score(&world), [army, economy + 20, researched, society]);

    world
        .insert_building(
            player,
            crate::BuildingKind::House,
            TileRect::from_xywh(190, 114, 2, 2),
            true,
        )
        .unwrap();
    let [_, _, _, housed] = score(&world);
    assert!(housed > society);
    assert_eq!(score(&world), [army, economy + 20, researched, housed]);
}
