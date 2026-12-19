use super::*;
use aoe_core::Tick;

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
fn returning_more_than_half_a_march_counts_once() {
    for (goal, count) in [(15, 0), (14, 1)] {
        let (mut w, id) = army();
        w.issue_move(id, at(40)).unwrap();
        for _ in 0..500 {
            w.advance();
            if w.unit(id).unwrap().position.tile_floor().x == 20 {
                break;
            }
        }
        assert_eq!(w.unit(id).unwrap().position.tile_floor().x, 20);
        w.issue_move(id, at(goal)).unwrap();
        w.issue_move(id, at(goal)).unwrap();
        check(&w, [count, 0, 0]);
    }
}

#[test]
fn idle_requires_enemy_knowledge_and_a_minute_boundary() {
    let (mut w, id) = army();
    w.issue_stance(OWNER, &[id], aoe_core::CombatStance::NoAttack)
        .unwrap();
    w.tick = Tick(599);
    w.advance();
    check(&w, [0; 3]);
    let enemy = w.spawn_villager(OTHER, at(11)).unwrap();
    assert!(w.unit_visible_to(OWNER, enemy));
    w.tick = Tick(1198);
    w.advance();
    check(&w, [0; 3]);
    w.advance();
    check(&w, [0, 1, 0]);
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
fn marching_snapshot_and_hash_ignore_waste_and_load_forgets_it() {
    let (mut w, id) = army();
    w.issue_move(id, at(40)).unwrap();
    w.sample_waste();
    w.sample_waste();
    assert!(!w.waste.marches.is_empty());
    let save = w.snapshot([0; 32]).unwrap();
    let bytes = postcard::to_allocvec(&save).unwrap();
    let hash = w.canonical_hash();
    w.waste = Default::default();
    assert_eq!(hash, w.canonical_hash());
    assert_eq!(
        bytes,
        postcard::to_allocvec(&w.snapshot([0; 32]).unwrap()).unwrap()
    );
    let mut loaded = GameWorld::new(Default::default()).unwrap();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    assert!(loaded.waste.marches.is_empty());
    assert!(loaded.movement_order(id).is_some());
    check(&loaded, [0; 3]);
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
