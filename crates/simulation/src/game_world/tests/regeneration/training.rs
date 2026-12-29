use super::*;
use crate::game_world::economy::placement::perimeter;
use crate::{BuildingKind, UnitKind, VILLAGE_RULES};

fn center_with_one_exit(w: &mut GameWorld, exit: TileCoord) -> EntityId {
    let player = PlayerId(0);
    let footprint = TileRect::from_xywh(exit.x - 4, exit.y - 4, 4, 4);
    let center = w
        .insert_building(player, BuildingKind::TownCenter, footprint, true)
        .unwrap();
    for tile in perimeter(footprint)
        .into_iter()
        .filter(|&tile| tile != exit)
    {
        w.economy.blocked_tiles.insert(tile);
    }
    w.economy.players.get_mut(&player).unwrap().stockpile.food = VILLAGE_RULES.villager_food_cost;
    center
}

fn train_at(w: &mut GameWorld, center: EntityId, exit: TileCoord) {
    w.issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    advance(w, VILLAGE_RULES.villager_training_seconds);
    assert!(w.building(center).unwrap().production_queue.is_empty());
    let unit = w.units().next().unwrap();
    assert_eq!(unit.kind, UnitKind::Villager);
    assert_eq!(unit.position.tile_floor(), exit);
}

#[test]
fn tree_recovery_leaves_the_last_training_exit_open() {
    let (mut w, [_, _, tree]) = tree_line();
    w.deplete_resource(tree.id, tree.initial_amount).unwrap();
    let center = center_with_one_exit(&mut w, tree.tile);
    recover_after(&mut w, 900);
    assert_eq!(w.resource_remaining(tree.id), Some(0));
    train_at(&mut w, center, tree.tile);
}
