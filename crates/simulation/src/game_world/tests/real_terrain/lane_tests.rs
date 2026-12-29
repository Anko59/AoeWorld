//! Opposing workers must clear a player's one-tile building lane.
use super::*;
use crate::game_world::terrain_fixtures::build;

#[test]
fn a_worker_partly_overlapped_by_a_new_building_escapes_without_teleporting() {
    let mut f = build("forest");
    let start = WorldPosition::new(153756, 155126); // seed-1 minute-16 observation
    let id = f.world.spawn_villager(PlayerId(0), start).unwrap();
    assert!(f.world.body_position_clear(UnitKind::Villager, start));
    let footprint = TileRect::from_xywh(147, 151, 3, 3);
    assert!(!footprint.contains(start.tile_floor()));
    f.world
        .insert_building(PlayerId(0), BuildingKind::Barracks, footprint, true)
        .unwrap();
    assert!(!f.world.body_position_clear(UnitKind::Villager, start));
    let goal = center(159, 148);
    f.world.issue_move(id, goal).unwrap();
    let (speed, denominator) = f.world.movement_speed(UnitKind::Villager, PlayerId(0));
    let bound = speed.div_ceil(denominator) as i64;
    let mut previous = start;
    for _ in 0..2400 {
        let escaping = !f.world.body_position_clear(UnitKind::Villager, previous);
        f.world.advance();
        let at = f.world.unit(id).unwrap().position;
        let dx = i64::from(at.x) - i64::from(previous.x);
        let dy = i64::from(at.y) - i64::from(previous.y);
        // Match the established real-terrain metric's two-subunit integer
        // interpolation tolerance after recovery; escaping itself stays strict.
        assert!(dx * dx + dy * dy <= (bound + 2).pow(2));
        if escaping {
            assert!(
                dx * dx + dy * dy <= bound * bound,
                "escape must spend normal movement credit"
            );
        }
        previous = at;
        if at == goal {
            break;
        }
    }
    eprintln!(
        "overlapped worker: {:?} -> {goal:?}",
        f.world.unit(id).unwrap().position
    );
    assert_eq!(f.world.unit(id).unwrap().position, goal);
}
