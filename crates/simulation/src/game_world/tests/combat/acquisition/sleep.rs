//! Fighters with nothing near sleep out of the acquisition rotation and
//! look again when another player's unit or building arrives near them. The
//! work-sleep switch leaves them as they are, so the on and off worlds of
//! these tests fight the same; each pairing also checks the economy around.
use super::*;

fn quiet(sleep: bool, count: i32) -> (GameWorld, Vec<EntityId>) {
    let mut w = world();
    w.set_work_sleep(sleep);
    let ids = (0..count)
        .map(|n| {
            w.spawn_militia(PlayerId(0), at(100 + n % 8, 100 + n / 8))
                .unwrap()
        })
        .collect();
    (w, ids)
}

fn pair_tick(on: &mut GameWorld, off: &mut GameWorld, tick: u32) {
    assert_eq!(on.advance(), off.advance(), "acquisition changes at {tick}");
    assert_eq!(
        on.canonical_hash_hex(),
        off.canonical_hash_hex(),
        "acquisition hash at {tick}"
    );
}

#[test]
fn an_idle_army_without_threats_stops_visiting_its_units() {
    let (mut on, _) = quiet(true, 64);
    let (mut off, _) = quiet(false, 64);
    let mut visits = 0;
    for tick in 0..240 {
        pair_tick(&mut on, &mut off, tick);
        visits += on.combat_stats().acquisition_checks;
    }
    assert!(visits < 128, "quiet army made {visits} unit visits");
    assert_eq!(on.combat_stats().acquisition_slept, 64);
    // One that is awake takes a few bits here, one that sleeps its whole look.
    let [empty, asleep] =
        [&quiet(true, 0).0, &on].map(|w| w.retained_memory_bytes()["combat_wakes"]);
    assert!(
        asleep >= empty + 64 * 16,
        "64 sleepers: {empty} to {asleep} bytes"
    );
    pair_tick(&mut on, &mut off, 240);
}

#[test]
fn an_enemy_entering_a_sleeping_region_wakes_the_same_rotation_turn() {
    let (mut on, ids) = quiet(true, 16);
    let (mut off, _) = quiet(false, 16);
    let mut target = None;
    for tick in 0..600 {
        if tick == 100 {
            for w in [&mut on, &mut off] {
                let enemy = w.spawn_villager(PlayerId(1), at(128, 100)).unwrap();
                w.issue_move(enemy, at(105, 100)).unwrap();
                target = Some(enemy);
            }
        }
        pair_tick(&mut on, &mut off, tick);
    }
    assert!(on.unit(target.unwrap()).is_none_or(|u| u.hp < u.max_hp));
    assert!(ids.iter().any(|&id| on.unit(id).is_some()));
}

#[test]
fn a_sleeping_source_wakes_on_orders_and_stance_changes() {
    let (mut on, ids) = quiet(true, 1);
    let (mut off, _) = quiet(false, 1);
    for tick in 0..500 {
        for w in [&mut on, &mut off] {
            if tick == 50 {
                w.issue_move(ids[0], at(110, 100)).unwrap();
            }
            if tick == 100 {
                w.issue_stop(PlayerId(0), ids[0]).unwrap();
                w.issue_stance(PlayerId(0), &ids, aoe_core::CombatStance::NoAttack)
                    .unwrap();
            }
            if tick == 150 {
                w.spawn_villager(PlayerId(1), at(106, 100)).unwrap();
            }
            if tick == 200 {
                w.issue_stance(PlayerId(0), &ids, aoe_core::CombatStance::Aggressive)
                    .unwrap();
            }
        }
        pair_tick(&mut on, &mut off, tick);
    }
}

#[test]
fn a_retained_enemy_corpse_does_not_keep_an_idle_fighter_awake() {
    let (mut on, _) = quiet(true, 1);
    let (mut off, _) = quiet(false, 1);
    let mut enemy = None;
    for w in [&mut on, &mut off] {
        enemy = Some(w.spawn_villager(PlayerId(1), at(102, 100)).unwrap());
    }
    let mut visits = 0;
    for n in 0..180 {
        if n == 20 {
            for w in [&mut on, &mut off] {
                w.issue_delete(PlayerId(1), &[enemy.unwrap()]).unwrap();
            }
        }
        pair_tick(&mut on, &mut off, n);
        if n >= 60 {
            visits += on.combat_stats().acquisition_checks;
        }
    }
    assert_eq!(
        on.unit(enemy.unwrap()).unwrap().hp,
        0,
        "the corpse must still be resident"
    );
    assert!(
        visits < 3,
        "a corpse kept acquisition awake for {visits} turns"
    );
}

#[test]
fn a_loaded_soldier_does_not_sleep_in_the_stance_of_a_new_one() {
    for fog_off in [false, true] {
        let mut saved = world();
        saved.set_fog_disabled(fog_off);
        let id = saved
            .spawn_kind(PlayerId(0), crate::UnitKind::Knight, at(40, 40))
            .unwrap();
        saved
            .issue_stance(PlayerId(0), &[id], aoe_core::CombatStance::NoAttack)
            .unwrap();
        for _ in 0..20 {
            saved.advance();
        }
        let snapshot = saved.snapshot([0; 32]).unwrap();

        let mut loaded = world();
        loaded
            .restore_snapshot(&snapshot, [0; 32], &|| false)
            .unwrap();
        assert_eq!(
            loaded.unit(id).unwrap().stance,
            aoe_core::CombatStance::NoAttack
        );
        assert!(!loaded.combat.quiet.resting(id), "fog off: {fog_off}");
        // The check of every tick compares each sleeper with the unit it fell asleep as.
        for _ in 0..40 {
            loaded.advance();
        }
    }
}
