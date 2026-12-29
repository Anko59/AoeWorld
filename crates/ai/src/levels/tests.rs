use super::*;

fn entry(level: Level, id: &'static str, rating: f64, uncertainty: f64) -> Entry {
    Entry {
        level,
        id,
        name: id,
        rating,
        uncertainty,
        family: None,
        play: Play::Brain(Config::default),
    }
}

fn of_family(id: &'static str) -> Entry {
    Entry {
        family: Some(id),
        ..entry(Level::Light, id, 1600.0, 20.0)
    }
}

fn ids(list: &[Entry]) -> Vec<&str> {
    offered(list).iter().map(|entry| entry.id).collect()
}

#[test]
fn a_level_within_the_uncertainty_of_a_lighter_one_is_left_out() {
    // 40 apart with deviations of 30 and 40: their combined uncertainty is 50.
    let list = [
        entry(Level::Light, "light", 1600.0, 30.0),
        entry(Level::Middle, "middle", 1640.0, 40.0),
        entry(Level::Heavy, "heavy", 1700.0, 10.0),
    ];
    assert_eq!(ids(&list), ["light", "heavy"]);
    assert!(!differ(&list[0], &list[1]));
    // Exactly at the uncertainty is not more than it; just beyond is.
    let edge = entry(Level::Middle, "edge", 1650.0, 40.0);
    assert!(!differ(&list[0], &edge));
    assert!(differ(
        &list[0],
        &entry(Level::Middle, "past", 1651.0, 40.0)
    ));
}

#[test]
fn a_mix_spreads_its_families_evenly_and_only_the_seed_says_who_sits_where() {
    let list = [
        entry(Level::Light, "outside", 1900.0, 0.0),
        of_family("infantry"),
        of_family("cavalry"),
        of_family("archers"),
    ];
    let dealt = |seats, seed| -> Vec<_> {
        let seats = deal(&list, seats, seed);
        seats.into_iter().map(|entry| entry.id).collect()
    };
    for seed in 0..20 {
        let seats = dealt(199, seed);
        let mut counts = ["infantry", "cavalry", "archers"]
            .map(|family| seats.iter().filter(|id| **id == family).count());
        counts.sort_unstable();
        assert_eq!(counts, [66, 66, 67], "seed {seed}");
        assert_eq!(seats, dealt(199, seed));
    }
    assert_ne!(dealt(199, 1), dealt(199, 2));
    // Fewer seats than families: nobody plays twice.
    let mut two = dealt(2, 7);
    two.dedup();
    assert_eq!(two.len(), 2);
}

#[test]
fn this_build_has_todays_ai_and_the_winner_and_unique_ids() {
    assert_eq!(ids(LEVELS), [TODAY, "r2_024_a_better_harvest_guard_bad_s"]);
    let mixed: Vec<_> = mix(LEVELS).iter().map(|entry| entry.name).collect();
    assert_eq!(
        mixed,
        [
            "Harvest Ledger",
            "Iron Castle Tide",
            "Wind behind the Swords",
            "Knight Wave Harvest",
            "Storm and Tide"
        ]
    );
    let mut all: Vec<_> = LEVELS.iter().map(|entry| entry.id).collect();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), LEVELS.len());
}

#[test]
fn the_pool_joins_only_the_mix_and_preserves_the_maintained_choices() {
    let mut extra = entry(Level::Light, "tiny", 2000.0, 0.1);
    extra.family = Some("tiny");
    extra.play = Play::Pool {
        decision_hz: 2.0,
        make: harvest_ledger::player,
    };
    let list = with_pool(&[extra]).unwrap();
    assert_eq!(usual(&list).unwrap().id, usual(LEVELS).unwrap().id);
    let ids = |seed| {
        deal(&list, list.len(), seed)
            .into_iter()
            .map(|e| e.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(53), ids(53));
    assert_ne!(ids(53), ids(54));
    for e in &list {
        assert_eq!(ids(53).iter().filter(|id| **id == e.id).count(), 1);
    }
    assert!(with_pool(&[extra, extra]).is_err());
    extra.level = Level::Heavy;
    assert!(with_pool(&[extra]).is_err());
}
