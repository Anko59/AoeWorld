use super::*;
use crate::{ProductionKind, Tech};

#[test]
fn mixed_queue_runs_only_its_head_and_survives_snapshot_restore() {
    let (mut world, start) = crate::game_world::tests::snapshot_roundtrip::flat();
    let player = PlayerId(0);
    world.initialize_village(player, start).unwrap();
    let center = world.buildings().next().unwrap().id;
    world
        .issue_train(player, center, UnitKind::Villager)
        .unwrap();
    world.issue_research(player, center, Tech::Loom).unwrap();
    world
        .issue_train(player, center, UnitKind::Villager)
        .unwrap();
    advance(&mut world, 499);
    let building = world.building(center).unwrap();
    let queue = &building.production_queue;
    assert_eq!(queue[0].kind, ProductionKind::Unit(UnitKind::Villager));
    assert_eq!(queue[1].kind, ProductionKind::Technology(Tech::Loom));
    assert_eq!(queue[2].kind, ProductionKind::Unit(UnitKind::Villager));
    assert_eq!((queue[0].progress_ticks, queue[1].progress_ticks), (499, 0));
    let snapshot = world.snapshot([0; 32]).unwrap();
    let (mut restored, _) = crate::game_world::tests::snapshot_roundtrip::flat();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.building(center).unwrap().production_queue, *queue);

    for game in [&mut world, &mut restored] {
        game.advance();
        assert_eq!(
            game.building(center).unwrap().production_queue[0].progress_ticks,
            0
        );
        game.advance();
        assert_eq!(
            game.building(center).unwrap().production_queue[0].progress_ticks,
            1
        );
        assert_eq!(
            game.building(center).unwrap().production_queue[1].progress_ticks,
            0
        );
        let remaining = game.building(center).unwrap().production_queue[0].total_ticks - 1;
        advance(game, remaining.try_into().unwrap());
        assert!(game.has_researched(player, Tech::Loom));
        assert_eq!(
            game.building(center).unwrap().production_queue[0].progress_ticks,
            0
        );
    }
    assert_eq!(world.canonical_hash(), restored.canonical_hash());
}

#[test]
fn queued_tech_is_reserved_across_buildings_and_cancels_by_id() {
    let (mut world, _, center) = village();
    let player = PlayerId(0);
    let other = world
        .place_town_center(player, TileCoord::new(120, 120))
        .unwrap();
    let before = world.player_economy(player).unwrap().stockpile;
    world
        .issue_train(player, center, UnitKind::Villager)
        .unwrap();
    world.issue_research(player, center, Tech::Loom).unwrap();
    world
        .issue_train(player, center, UnitKind::Villager)
        .unwrap();
    assert_eq!(
        world.issue_research(player, other, Tech::Loom),
        Err(EconomyError::ResearchBusy)
    );
    world.advance();
    let queue = &world.building(center).unwrap().production_queue;
    let tech = queue[1].id;
    let tail = queue[2].id;
    world
        .issue_cancel_production(player, center, tech, false)
        .unwrap();
    world
        .issue_cancel_production(player, center, tech, false)
        .unwrap();
    assert_eq!(
        world.player_economy(player).unwrap().stockpile.gold,
        before.gold
    );
    world
        .issue_cancel_production(player, center, tail, false)
        .unwrap();
    assert_eq!(
        world.player_economy(player).unwrap().stockpile.food,
        before.food - 50
    );
    assert_eq!(
        world.building(center).unwrap().production_queue[0].progress_ticks,
        1
    );
    world.issue_research(player, other, Tech::Loom).unwrap();
}
