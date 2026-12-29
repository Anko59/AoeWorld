use super::*;

const OWNER: PlayerId = PlayerId(2);
const OTHER: PlayerId = PlayerId(1);

fn at(x: i32) -> WorldPosition {
    WorldPosition::new(x * 1024 + 512, 10 * 1024 + 512)
}

fn army() -> (GameWorld, EntityId) {
    let mut w = GameWorld::new(Default::default()).unwrap();
    let id = w.spawn_kind(OWNER, UnitKind::Militia, at(10)).unwrap();
    w.spawn_villager(OTHER, at(80)).unwrap();
    (w, id)
}

fn check(w: &GameWorld, expected: [u64; 3]) {
    let counters = w.counters();
    for (name, count) in [
        "ai_march_reversals",
        "ai_army_idle_minutes",
        "ai_stuck_unit_minutes",
    ]
    .into_iter()
    .zip(expected)
    {
        assert_eq!(counters[name], count, "{name}");
        assert_eq!(counters[&format!("{name}_2")], count);
        assert_eq!(counters[&format!("{name}_1")], 0);
    }
}

#[test]
fn wedged_order_needs_two_samples_and_progress_breaks_the_streak() {
    let (mut w, id) = army();
    w.issue_move(id, at(40)).unwrap();
    w.sample_waste();
    check(&w, [0; 3]);
    w.sample_waste();
    check(&w, [0, 0, 1]);
    w.advance();
    w.sample_waste();
    check(&w, [0, 0, 1]);
}

#[test]
fn formation_reversal_counts_each_marching_member() {
    let (mut w, id) = army();
    let ids = [id, w.spawn_kind(OWNER, UnitKind::Militia, at(11)).unwrap()];
    let send = |w: &mut GameWorld, goal| {
        w.issue_formation_move(
            OWNER,
            &ids,
            aoe_core::Formation::Line,
            at(goal),
            false,
            false,
        )
        .unwrap();
    };
    send(&mut w, 60);
    for _ in 0..500 {
        w.advance();
        if ids
            .iter()
            .all(|&id| w.unit(id).unwrap().position.tile_floor().x >= 20)
        {
            break;
        }
    }
    send(&mut w, 10);
    check(&w, [2, 0, 0]);
}
