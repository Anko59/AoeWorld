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
    let minute = 60 * u64::from(w.config().tick_hz);
    w.tick = Tick(minute - 1);
    w.advance();
    check(&w, [0; 3]);
    let enemy = w.spawn_villager(OTHER, at(11)).unwrap();
    assert!(w.unit_visible_to(OWNER, enemy));
    w.tick = Tick(2 * minute - 2);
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
    loaded.sample_waste();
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

#[test]
fn idle_samples_follow_the_world_tick_rate() {
    for tick_hz in [10, 20] {
        let minute = 60 * u64::from(tick_hz);
        let mut w = GameWorld::new(aoe_core::WorldConfig {
            tick_hz,
            ..Default::default()
        })
        .unwrap();
        let id = w.spawn_kind(OWNER, UnitKind::Militia, at(10)).unwrap();
        w.issue_stance(OWNER, &[id], aoe_core::CombatStance::NoAttack)
            .unwrap();
        w.spawn_villager(OTHER, at(11)).unwrap();
        for (tick, minutes) in [
            (minute / 2 - 1, 0),
            (minute - 1, 1),
            (minute + minute / 2 - 1, 1),
            (2 * minute - 1, 2),
        ] {
            w.tick = Tick(tick);
            w.advance();
            check(&w, [0, minutes, 0]);
        }
    }
}

#[test]
fn queued_formation_leg_starts_at_the_waypoint() {
    let (mut w, id) = army();
    let ids = [id, w.spawn_kind(OWNER, UnitKind::Militia, at(11)).unwrap()];
    for (goal, queued) in [(60, false), (120, true)] {
        w.issue_formation_move(
            OWNER,
            &ids,
            aoe_core::Formation::Line,
            at(goal),
            queued,
            false,
        )
        .unwrap();
    }
    for _ in 0..2000 {
        w.advance();
        if ids
            .iter()
            .all(|&id| w.unit(id).unwrap().position.tile_floor().x >= 90)
        {
            break;
        }
    }
    assert!(
        ids.iter()
            .all(|&id| w.unit(id).unwrap().position.tile_floor().x >= 90)
    );
    check(&w, [0; 3]);
    w.issue_formation_move(OWNER, &ids, aoe_core::Formation::Line, at(60), false, false)
        .unwrap();
    check(&w, [2, 0, 0]);
}

#[test]
fn snapshot_keeps_zero_keys_for_a_seat_without_units() {
    let (mut w, _) = GameWorld::default_with_village(Seed(24));
    for id in w.units().map(|u| u.id).collect::<Vec<_>>() {
        w.remove_unit(id);
    }
    let save = w.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(w.config()).unwrap();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    assert_eq!(loaded.units().count(), 0);
    let counters = loaded.counters();
    for name in [
        "ai_march_reversals_0",
        "ai_army_idle_minutes_0",
        "ai_stuck_unit_minutes_0",
    ] {
        assert_eq!(counters[name], 0);
    }
}

#[test]
fn packed_roster_ignores_civilians_and_releases_capacity() {
    let (mut w, id) = army();
    assert_eq!(std::mem::size_of_val(&w.waste.marches[&id]), 8);
    let mut soldier = w.unit(id).unwrap();
    for i in 0..256 {
        soldier.id = EntityId(1_000_000 + i);
        w.waste.register(&soldier);
    }
    assert_eq!(w.waste.marches.len(), 257);
    assert!(w.waste.marches.capacity() < 1024);
    for i in 0..256 {
        w.waste.remove(EntityId(1_000_000 + i));
    }
    assert!(w.waste.marches.capacity() < 16);
    w.remove_unit(id);
    assert!(w.waste.marches.is_empty());
}

#[test]
fn global_visibility_counts_each_idle_owner_once() {
    let (mut w, _) = army();
    w.spawn_kind(OTHER, UnitKind::Militia, at(81)).unwrap();
    w.spawn_kind(OWNER, UnitKind::Militia, at(12)).unwrap();
    w.sample_waste();
    check(&w, [0; 3]);
    w.set_fog_disabled(true);
    w.sample_waste();
    let counters = w.counters();
    assert_eq!(counters["ai_army_idle_minutes_1"], 1);
    assert_eq!(counters["ai_army_idle_minutes_2"], 2);
    assert_eq!(counters["ai_army_idle_minutes"], 3);
}

#[test]
fn distant_samples_preserve_the_origin_and_subtile_motion() {
    let (mut w, id) = army();
    w.issue_move(id, at(400)).unwrap();
    let index = w.lookup[&id];
    w.units[index].state.position = at(200);
    w.sample_waste();
    w.units[index].state.position.x += 1;
    w.sample_waste();
    check(&w, [0; 3]);
    w.sample_waste();
    w.record_march(id, at(10), true);
    check(&w, [1, 0, 1]);
}

#[test]
fn the_table_holds_soldiers_only_and_a_death_removes_the_entry() {
    let (mut w, id) = army();
    for i in 0..300 {
        w.spawn_villager(OTHER, at(20 + i % 50)).unwrap();
    }
    // Hundreds of civilians and ids around the soldier add no entries.
    assert_eq!(w.waste.marches.len(), 1);
    assert!(w.waste.marches.capacity() < 16);
    w.issue_move(id, at(40)).unwrap();
    w.sample_waste();
    assert_eq!(w.waste.marches.len(), 1);
    w.kill_unit(w.lookup[&id]);
    w.remove_unit(id);
    assert!(w.waste.marches.is_empty());
    assert!(w.waste.marches.capacity() < 16);
}

/// The enemy-known answer of the first version: scan every building and unit.
fn scanned_enemy_exists(w: &GameWorld, player: PlayerId) -> bool {
    w.buildings()
        .filter(|b| !b.is_unstarted())
        .map(|b| b.player)
        .chain(w.units().filter(|u| u.hp > 0).map(|u| u.player))
        .any(|owner| w.is_enemy(player, owner))
}

#[test]
fn enemy_knowledge_reads_the_presence_totals_like_the_scan_did() {
    let (mut w, _) = army();
    w.set_fog_disabled(true);
    let agree = |w: &GameWorld| {
        for player in [OWNER, OTHER, PlayerId(3)] {
            assert_eq!(
                w.knows_enemy(player),
                scanned_enemy_exists(w, player),
                "{player:?}"
            );
        }
    };
    for seat in [OWNER, OTHER, PlayerId(3)] {
        w.economy.players.insert(
            seat,
            crate::PlayerEconomy {
                player: seat,
                stockpile: crate::Stockpile::default(),
                population_used: 0,
                upkeep_remainder: 0,
                upkeep_shortage: false,
                upkeep_slow_ticks: 0,
                wood_remainder: 0,
                wood_short_seconds: 0,
                population_cap: 5,
                age: crate::Age::Dark,
                researched: 0,
                market_prices: crate::MarketPrices::default(),
            },
        );
    }
    agree(&w);
    assert!(w.knows_enemy(OWNER));
    let extra = w.spawn_villager(PlayerId(3), at(90)).unwrap();
    agree(&w);
    w.set_diplomatic_stance(OWNER, OTHER, aoe_core::DiplomaticStance::Ally)
        .unwrap();
    w.set_diplomatic_stance(OWNER, PlayerId(3), aoe_core::DiplomaticStance::Neutral)
        .unwrap();
    agree(&w);
    assert!(!w.knows_enemy(OWNER));
    w.kill_unit(w.lookup[&extra]);
    agree(&w);
    for id in w.units().map(|u| u.id).collect::<Vec<_>>() {
        w.kill_unit(w.lookup[&id]);
    }
    agree(&w);
    assert!(!w.knows_enemy(OWNER));
}
