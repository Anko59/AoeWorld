//! Everyone of the owner's gets through a closed gate in a closed wall on real
//! ground, whatever the order, and it shuts behind them (#999).
use super::*;
use crate::game_world::terrain_fixtures::build;
use aoe_core::{FIXED_SUBUNITS_PER_TILE, Formation, TileRect};

const OWNER: PlayerId = PlayerId(1);
const ENEMY: PlayerId = PlayerId(2);

/// A palisade at y = 150 from the river to the map edge closes the south-east
/// of the river fixture; its gate stands at x 158 to 161.
pub(super) fn wall(world: &mut GameWorld, owner: PlayerId) -> EntityId {
    let edge = world.config.width_tiles;
    let line = || (84..edge).filter(|x| !(158..162).contains(x));
    // From inside the river (water tiles refuse a wall) to the map edge.
    for x in line() {
        let piece = TileRect::from_xywh(x, 150, 1, 1);
        let _ = world.insert_building(owner, BuildingKind::PalisadeWall, piece, true);
    }
    let open: Vec<_> = line()
        .filter(|&x| world.tile_passable(TileCoord::new(x, 150)))
        .collect();
    assert!(open.is_empty(), "a way around the wall at x {open:?}");
    let gate = TileRect::from_xywh(158, 150, 4, 1);
    world
        .insert_building(owner, BuildingKind::PalisadeGate, gate, true)
        .unwrap()
}

fn walled() -> (GameWorld, EntityId) {
    let mut world = build("river").world;
    let gate = wall(&mut world, OWNER);
    for _ in 0..4 {
        world.advance();
    }
    assert!(!world.building(gate).unwrap().gate_open);
    (world, gate)
}

fn militia(world: &mut GameWorld, player: PlayerId, count: i32, x: i32, y: i32) -> Vec<EntityId> {
    (0..count)
        .map(|n| {
            world
                .spawn_militia(player, center(x + 2 * (n % 5), y + 2 * (n / 5)))
                .unwrap()
        })
        .collect()
}

fn south(world: &GameWorld, ids: &[EntityId]) -> usize {
    ids.iter()
        .filter_map(|&id| world.unit(id))
        .filter(|u| u.hp > 0 && u.position.y > 151 * FIXED_SUBUNITS_PER_TILE)
        .count()
}

fn until(world: &mut GameWorld, ticks: u32, done: impl Fn(&GameWorld) -> bool) -> bool {
    (0..ticks).any(|_| {
        world.advance();
        done(world)
    })
}

fn shuts(world: &mut GameWorld, gate: EntityId) {
    assert!(
        until(world, 200, |w| !w.building(gate).unwrap().gate_open),
        "the gate stays open behind them"
    );
}

#[test]
fn a_column_marches_through_its_closed_gate_and_the_enemy_behind_stays_out() {
    for formation in [Formation::Line, Formation::Box] {
        let (mut world, gate) = walled();
        let column = militia(&mut world, OWNER, 10, 152, 120);
        world
            .issue_formation_move(OWNER, &column, formation, center(160, 180), false, false)
            .unwrap();
        let through = until(&mut world, 1_600, |w| south(w, &column) == 10);
        assert!(through, "{formation:?}: {} of 10", south(&world, &column));
        shuts(&mut world, gate);
        let enemies = militia(&mut world, ENEMY, 5, 156, 135);
        let _ = world.issue_formation_move(
            ENEMY,
            &enemies,
            Formation::Line,
            center(170, 195),
            false,
            false,
        );
        until(&mut world, 600, |_| false);
        assert_eq!(south(&world, &enemies), 0, "the enemy found a way in");
    }
}

#[test]
fn a_lone_soldier_and_a_villager_walk_through_a_closed_gate_and_back() {
    let (mut world, gate) = walled();
    let ids = [
        world.spawn_militia(OWNER, center(150, 130)).unwrap(),
        world.spawn_villager(OWNER, center(168, 130)).unwrap(),
    ];
    for (y, count) in [(178, 2), (125, 0)] {
        for (id, x) in ids.into_iter().zip([150, 168]) {
            world.issue_move(id, center(x, y)).unwrap();
        }
        let there = until(&mut world, 2_400, |w| {
            south(w, &ids) == count
                && ids.iter().all(|&id| {
                    let unit = w.unit(id).unwrap();
                    !unit.moving && !unit.planning
                })
        });
        assert!(there, "{} of {count} are south", south(&world, &ids));
        shuts(&mut world, gate);
    }
}

#[test]
fn soldiers_attack_what_stands_behind_their_own_closed_gate() {
    for (kind, close) in [
        (UnitKind::Militia, true),
        (UnitKind::Archer, true),
        (UnitKind::Militia, false),
        (UnitKind::Archer, false),
    ] {
        let (mut world, _) = walled();
        let y = if close { 153 } else { 172 };
        let house = world
            .insert_building(
                ENEMY,
                BuildingKind::House,
                TileRect::from_xywh(172, y, 2, 2),
                true,
            )
            .unwrap();
        let full = world.building(house).unwrap().hp;
        let soldier = world
            .spawn_kind(OWNER, kind, center(172, if close { 141 } else { 128 }))
            .unwrap();
        world.issue_attack(OWNER, soldier, house).unwrap();
        let hit = until(&mut world, 1_600, |w| {
            w.building(house).is_none_or(|b| b.hp < full)
        });
        let at = world.unit(soldier).map(|u| u.position.tile_floor());
        assert!(hit, "{kind:?}, close {close}: stands at {at:?}");
    }
}
