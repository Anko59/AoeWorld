//! `Brain::note_damage`: a blow of ours landing (`ai/tests/test_review.py`).
use aoe_sdk::BuildingKind;

use super::fake::{FakeWorld, base, foreign_building, soldier, with_context};
use crate::blackboard::Blackboard;
use crate::brain;
use crate::config::Config;
use crate::view::{Building, Unit};

fn armed(count: u32, tile: (i32, i32)) -> Vec<Unit> {
    (0..count).map(|i| soldier(300 + i, tile)).collect()
}

fn world(foe_buildings: Vec<Building>, foes: Vec<Unit>) -> FakeWorld {
    let (mut units, buildings) = base(10);
    units.extend(armed(12, (60, 60)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemy_buildings = foe_buildings;
    world.enemies = foes;
    world
}

/// One decision's `note_damage` over `world`, with the board carried across.
fn observe(world: &FakeWorld, board: &mut Blackboard, attacking: bool) {
    with_context(world, &[], board, &Config::default(), |ctx| {
        ctx.board.attacking = attacking;
        brain::note_damage(ctx);
    });
}

#[test]
fn health_remembered_for_enemies_out_of_sight_is_dropped_when_the_table_grows_too_large() {
    let target = foreign_building(901, BuildingKind::Barracks, (64, 64));
    let mut board = Blackboard::default();
    for id in 10_000..14_100u32 {
        board.enemy_hp.insert(id, 10);
    }
    observe(&world(vec![target], vec![]), &mut board, false);
    assert_eq!(
        board.enemy_hp.keys().copied().collect::<Vec<_>>(),
        vec![901]
    );
}
