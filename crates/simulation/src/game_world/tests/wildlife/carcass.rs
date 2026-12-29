//! How long a group needs from the kill until every one of them has cut food off the carcass.
use super::*;
use aoe_core::FIXED_SUBUNITS_PER_TILE as TILE;

/// Seconds until all `n` villagers, sent from one side, gather a carcass at tile (100, 100)
/// moved by `(dx, dy)` hundredths of a tile from its centre.
fn seconds(kind: AnimalKind, n: i32, (dx, dy): (i32, i32)) -> f64 {
    let mut w = world();
    let centre = at(100, 100);
    let spot = WorldPosition::new(centre.x + dx * TILE / 100, centre.y + dy * TILE / 100);
    let animal = w.spawn_animal(kind, spot).unwrap();
    let ids: Vec<_> = (0..n)
        .map(|i| {
            w.spawn_villager(PlayerId(0), at(96 - i / 3, 99 + i % 3))
                .unwrap()
        })
        .collect();
    w.strike_animal(animal, ids[0], 255);
    w.issue_hunt(PlayerId(0), &ids, animal).unwrap();
    let hz = w.config().tick_hz;
    let mut started = vec![None; ids.len()];
    for tick in 0..60 * hz {
        w.advance();
        for (id, start) in ids.iter().zip(&mut started) {
            let unit = w.unit(*id).unwrap();
            if start.is_none() && unit.carried.is_some() {
                *start = Some(tick);
                // The normal hard contact circle for stationary co-workers
                // (movement_step::contact::stationary_work_distance).
                let gap = i64::from(2 * unit.kind.collision_radius() * 75 + 99) / 100;
                for other in ids.iter().filter(|other| *other != id) {
                    let neighbour = w.unit(*other).unwrap();
                    if !neighbour.moving && neighbour.carried.is_some() {
                        let x = i64::from(unit.position.x - neighbour.position.x);
                        let y = i64::from(unit.position.y - neighbour.position.y);
                        assert!(x * x + y * y >= gap * gap, "{id:?} against {other:?}");
                    }
                }
            }
        }
        if started.iter().all(Option::is_some) {
            break;
        }
    }
    for (id, start) in ids.iter().zip(&started) {
        if start.is_none() {
            let unit = w.unit(*id).unwrap();
            eprintln!(
                "waiting {id:?}: {:?} at {:?}, hunt {:?}, movement {:?}, failure {:?}",
                unit.task,
                unit.position,
                w.hunting_target(*id),
                w.movement_order(*id),
                w.movement_failure(*id)
            );
        }
    }
    let at = |start: &Option<u32>| start.map_or(60.0, |t| f64::from(t) / f64::from(hz));
    let each: Vec<_> = started.iter().map(at).collect();
    let all = each.iter().copied().fold(0.0, f64::max);
    eprintln!(
        "CARCASS {kind:?} {n} men, off centre by {dx},{dy}: all after {all:.1} s, each {each:?}"
    );
    all
}

#[test]
fn six_villagers_reach_a_carcass_between_two_tiles_as_fast_as_one_on_a_tile() {
    for kind in [AnimalKind::Sheep, AnimalKind::Deer] {
        let middle = seconds(kind, 6, (0, 0));
        for off in [(49, 0), (0, 49), (49, 49), (-50, 0), (0, -50), (-50, -50)] {
            let between = seconds(kind, 6, off);
            assert!(
                between < 60.0 && between <= middle + 1.5,
                "{kind:?} at {off:?}: {between:.1} s, on the tile {middle:.1} s"
            );
        }
    }
}

#[test]
fn six_hunters_start_cutting_one_deer_or_boar_within_sheep_time_plus_the_walk() {
    // The furthest start is five tiles west and one north or south.
    // Allow one extra walk at the villager's 4/5 tiles per second.
    let walk = 26.0_f64.sqrt() * 5.0 / 4.0;
    let sheep = seconds(AnimalKind::Sheep, 6, (0, 0));
    assert!(sheep < 60.0 - walk);
    for kind in [AnimalKind::Deer, AnimalKind::Boar] {
        let elapsed = seconds(kind, 6, (0, 0));
        assert!(elapsed <= sheep + walk, "{kind:?}: {elapsed}s vs {sheep}s");
    }
}
