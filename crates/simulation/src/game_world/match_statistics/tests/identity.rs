//! The waste counters only observe: the same game with and without them
//! has the same world hash at every step.
use super::*;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::new(x * 1024 + 512, y * 1024 + 512)
}

/// Three seats with armies that march, reverse, fight and idle in sight of
/// each other, played for a few thousand ticks. Returns the hash of every
/// 25th tick.
fn play(tracked: bool) -> (Vec<[u8; 32]>, u64) {
    let mut w = GameWorld::new(Default::default()).unwrap();
    w.waste.off = !tracked;
    let seats = [PlayerId(1), PlayerId(2), PlayerId(3)];
    let mut groups: Vec<Vec<EntityId>> = Vec::new();
    for (s, &seat) in seats.iter().enumerate() {
        let mut ids = Vec::new();
        for i in 0..12 {
            let kind = if i % 3 == 0 {
                UnitKind::Archer
            } else {
                UnitKind::Militia
            };
            let x = 20 + 40 * s as i32 + i % 4;
            ids.push(w.spawn_kind(seat, kind, at(x, 20 + i / 4)).unwrap());
        }
        w.spawn_villager(seat, at(20 + 40 * s as i32, 30)).unwrap();
        groups.push(ids);
    }
    let mut hashes = Vec::new();
    for tick in 0..2500u32 {
        if tick % 400 == 0 {
            for (s, ids) in groups.iter().enumerate() {
                let next = (s + 1 + (tick / 400) as usize % 2) % 3;
                let goal = at(20 + 40 * next as i32, 24);
                let live: Vec<_> = ids
                    .iter()
                    .copied()
                    .filter(|&i| w.unit(i).is_some())
                    .collect();
                if tick % 800 == 0 {
                    let _ = w.issue_formation_move(
                        seats[s],
                        &live,
                        aoe_core::Formation::Line,
                        goal,
                        true,
                        false,
                    );
                } else {
                    for &id in &live {
                        let _ = w.issue_attack_move(id, goal);
                    }
                }
            }
        }
        w.advance();
        if tick % 25 == 0 {
            hashes.push(w.canonical_hash());
        }
    }
    let c = w.counters();
    let seen = c["ai_march_reversals"] + c["ai_army_idle_minutes"] + c["ai_stuck_unit_minutes"];
    (hashes, seen)
}

#[test]
fn waste_tracking_never_changes_the_game() {
    let (observed, seen) = play(true);
    let (silent, none) = play(false);
    assert!(seen > 0, "the hooks ran and counted something");
    assert_eq!(none, 0);
    assert_eq!(observed.len(), silent.len());
    if let Some(step) = observed.iter().zip(&silent).position(|(a, b)| a != b) {
        panic!("worlds differ from tick {}", step * 25);
    }
}

#[test]
fn one_kill_of_each_possible_victim_has_its_own_selection_key() {
    let mut world = GameWorld::new(Default::default()).unwrap();
    let own = PlayerId(0);
    let pos = WorldPosition::new(512, 512);
    let winner = world.spawn_kind(own, UnitKind::Militia, pos).unwrap();
    let loser = world.spawn_kind(PlayerId(1), UnitKind::Scout, pos).unwrap();
    for kind in UnitKind::CODES {
        world.tally_unit_death(Some(winner), loser, kind);
    }
    let rows = world.selected_combat_records(own, &[winner]);
    let tally = &rows[0].kills_by;
    assert_eq!(tally.len(), UnitKind::COUNT);
    for kind in UnitKind::CODES {
        assert_eq!(tally.get(&kind.actor_key()), Some(&1));
    }
}
