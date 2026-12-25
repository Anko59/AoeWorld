//! The blackboard: counters, cooldowns and the defaults the managers rely on.
use crate::blackboard::Blackboard;

#[test]
fn a_new_blackboard_remembers_nothing_and_starts_its_clocks_in_the_past() {
    let board = Blackboard::default();
    assert!(board.tracked.is_empty() && board.bad_resources.is_empty());
    assert!(board.bad_sites.is_empty() && board.blocked_units.is_empty());
    assert!(board.plans.is_empty() && board.builders.is_empty());
    assert!(board.stats.is_empty() && board.cooldowns.is_empty());
    assert_eq!(board.home, None);
    assert_eq!(board.threat_until, -1);
    assert_eq!(board.raid_started, -1);
    assert_eq!(board.saving_tick, -1_000_000_000);
    assert_eq!(board.hold_villagers_tick, -1_000_000_000);
    assert!(!board.attacking);
    assert_eq!(board.attack_target, None);
}

#[test]
fn bump_counts_from_zero() {
    let mut board = Blackboard::default();
    board.bump("orders");
    board.bump("orders");
    board.bump("order:move");
    assert_eq!(board.stats.get("orders").copied(), Some(2));
    assert_eq!(board.stats.get("order:move").copied(), Some(1));
    assert_eq!(board.stats.get("other").copied(), None);
}

#[test]
fn a_cooldown_holds_until_its_last_tick() {
    let mut board = Blackboard::default();
    assert!(!board.cooling("farm:9", 100));
    board.cool("farm:9", 100, 50);
    assert!(board.cooling("farm:9", 100));
    assert!(board.cooling("farm:9", 149));
    assert!(!board.cooling("farm:9", 150));
    assert!(!board.cooling("farm:10", 100));
}

#[test]
fn a_full_cooldown_table_drops_expired_entries_so_it_stays_bounded() {
    let mut board = Blackboard::default();
    for i in 0..2048 {
        board.cooldowns.insert(format!("old:{i}"), 5);
    }
    board.cooldowns.insert("live".to_string(), 500);
    board.cool("new", 100, 10);
    assert_eq!(
        board.cooldowns.len(),
        2,
        "only the live and the new entry stay"
    );
    assert!(board.cooling("live", 100) && board.cooling("new", 100));
}

#[test]
fn pruning_a_memory_by_one_walk_keeps_what_asking_a_set_about_each_entry_kept() {
    use crate::context::Ids;
    use std::collections::{BTreeMap, BTreeSet};
    // A fixed sequence: the cases must not change between runs.
    let mut state = 11_u64;
    let mut roll = |sides: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) % sides
    };
    let mut pruned = 0;
    for case in 0..300 {
        let span = 1 + roll(60) as u32;
        // Listed in any order and twice, as garrisons follow the units.
        let listed: Vec<u32> = (0..roll(80))
            .map(|_| roll(u64::from(span)) as u32)
            .collect();
        let memory: BTreeMap<u32, u64> = (0..roll(80))
            .map(|_| (roll(u64::from(span) + 5) as u32, roll(9)))
            .collect();
        let set: BTreeSet<u32> = listed.iter().copied().collect();
        let mut expected = memory.clone();
        expected.retain(|id, _| set.contains(id));
        let ids = Ids::new(listed.iter().copied());
        let mut walked = memory.clone();
        ids.prune(&mut walked);
        assert_eq!(walked, expected, "case {case}: {listed:?} on {memory:?}");
        assert!((0..span + 5).all(|id| ids.contains(id) == set.contains(&id)));
        pruned += memory.len() - walked.len();
    }
    assert!(pruned > 1000, "the cases must forget entries: {pruned}");
}

#[test]
fn a_walk_along_a_memory_answers_every_id_as_a_search_of_it_does() {
    use crate::play::combat::memory::Cursor;
    use std::collections::BTreeMap;
    let mut roll = super::rolls(17);
    let (mut found, mut behind) = (0, 0);
    for case in 0..300 {
        let mut memory = BTreeMap::new();
        for _ in 0..roll(40) {
            memory.insert(roll(60) as u32, roll(9));
        }
        let mut asked: Vec<u32> = (0..roll(60)).map(|_| roll(65) as u32).collect();
        // One list in three is in any order, one by id, one by id turned round.
        if case % 3 > 0 {
            asked.sort_unstable();
        }
        if case % 3 == 2 {
            asked.reverse();
        }
        let start = roll(65) as u32;
        let mut cursor = Cursor::new(&memory, start);
        let mut last = start;
        for &id in &asked {
            let answer = cursor.get(id);
            assert_eq!(answer, memory.get(&id), "case {case}: {id} of {asked:?}");
            found += usize::from(answer.is_some());
            behind += usize::from(id < last);
            last = last.max(id);
        }
    }
    assert!(found > 1000, "{found} ids were remembered");
    assert!(behind > 1000, "{behind} ids lay behind the walk");
}
