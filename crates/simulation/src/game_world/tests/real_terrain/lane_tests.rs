//! Opposing workers must clear a player's one-tile building lane.
use super::*;
use crate::game_world::terrain_fixtures::build;

#[test]
fn villagers_two_way_one_tile_building_lane_flows() {
    let mut f = build("forest");
    // Four contiguous three-tile buildings on each side, one tile between.
    for x in [44, 47, 50, 53] {
        for y in [47, 51] {
            f.world
                .insert_building(
                    PlayerId(0),
                    BuildingKind::Barracks,
                    TileRect::from_xywh(x, y, 3, 3),
                    true,
                )
                .unwrap();
        }
    }
    let mut traffic = Vec::new();
    for n in 0..4 {
        for (from, to) in [(40 - n, 60 + n), (60 + n, 40 - n)] {
            let id = f
                .world
                .spawn_villager(PlayerId(0), center(from, 50))
                .unwrap();
            let goal = center(to, 50);
            f.world.issue_move(id, goal).unwrap();
            traffic.push((id, goal));
        }
    }
    let mut arrived = 0;
    let mut last_tick = 0;
    for tick in 1..=6000 {
        f.world.advance();
        arrived = traffic
            .iter()
            .filter(|&&(id, goal)| {
                let u = f.world.unit(id).unwrap();
                u.position == goal && !u.moving && !u.planning
            })
            .count();
        last_tick = tick;
        if arrived == traffic.len() {
            break;
        }
    }
    eprintln!(
        "building lane: arrived={arrived}/{} last_tick={last_tick}",
        traffic.len()
    );
    for &(id, goal) in &traffic {
        let u = f.world.unit(id).unwrap();
        eprintln!(
            "worker {id:?} at {:?} goal={goal:?} moving={} planning={}",
            u.position, u.moving, u.planning
        );
    }
    assert_eq!(
        arrived,
        traffic.len(),
        "two-way traffic must leave the one-tile lane"
    );
}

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
