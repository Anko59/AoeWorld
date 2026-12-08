use super::*;

#[test]
fn every_declared_name_stands_for_one_number_and_every_path_is_listed_once() {
    let mut names: Vec<&str> = known()
        .iter()
        .filter_map(|known| known.declare.as_deref())
        .collect();
    names.sort_unstable();
    let count = names.len();
    names.dedup();
    assert_eq!(names.len(), count, "a declaration name twice");
    let mut paths: Vec<&str> = known().iter().map(|known| known.path.as_str()).collect();
    paths.sort_unstable();
    paths.dedup();
    assert_eq!(paths.len(), known().len(), "a path twice");
    for known in known() {
        // Wall time and memory have a better side but are never judged: they are noise.
        let judged = known.better != Better::Neither && !known.path.starts_with("cost.");
        assert_eq!(
            known.declare.is_some(),
            judged,
            "{}: a number is judged when it has a better side and is no wall time or memory",
            known.path
        );
    }
}

#[test]
fn the_committed_rows_file_parses() {
    if let Err(error) = parse(ROWS) {
        panic!("gates/benchmark/rows.json: {error}");
    }
    assert!(!known().is_empty());
}

#[test]
fn costs_come_before_effects_and_runner_timings_last() {
    let kinds: Vec<Kind> = known().iter().map(|known| known.kind).collect();
    assert!(
        kinds.windows(2).all(|pair| pair[0] <= pair[1]),
        "rows out of order: costs, then effects, then timings"
    );
    assert_eq!(kinds.first(), Some(&Kind::Cost));
    assert_eq!(
        known()[0].path,
        "cost.counted.per_tick",
        "instructions lead"
    );
}

/// Every number a window of the game report holds, as the comment's paths: a window with a choke,
/// a battle and every issuer, so no optional part is missing.
fn exposed() -> Vec<String> {
    use crate::game_score::{
        counters::{ISSUERS, IssuerTotals},
        windows::{Battle, Cost, Crossing, Efficiency, Necks, Service, Viewer},
    };
    let mut service = Service {
        choke: Some(Crossing::default()),
        battle: Some(Battle::default()),
        necks: Some(Necks::default()),
        viewer: Some(Viewer::default()),
        ..Service::default()
    };
    for issuer in ISSUERS {
        service
            .management
            .orders_by_issuer
            .insert((*issuer).to_owned(), IssuerTotals::default());
    }
    let world = aoe_simulation::GameWorld::new(
        aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap(),
    )
    .unwrap();
    service.group_ride_refusals = world
        .group_ride_refusals()
        .map(|(reason, count)| (reason.to_owned(), count))
        .collect();
    service.ai_commands = crate::game_score::windows::commands::KINDS
        .iter()
        .map(|kind| ((*kind).to_owned(), 0))
        .collect();
    service
        .planning
        .failed_search_work_by_caller
        .insert("returning.rs:85:64".to_owned(), 0);
    let counted = crate::game_score::counted::Counted {
        per_tick_main: Some(0),
        phases: Some(
            crate::game_score::profile::PHASES
                .iter()
                .map(|(phase, _)| (*phase).to_owned())
                .chain([crate::game_score::profile::OTHER.to_owned()])
                .map(|phase| (phase, 0))
                .collect(),
        ),
        per_tick_per_unit: Some(0),
        again: Some(0),
        ..Default::default()
    };
    let window = serde_json::json!({
        "service": service,
        "cost": Cost {
            counted: Some(counted),
            ..Cost::default()
        },
        "efficiency": Efficiency::default(),
    });
    let mut paths = Vec::new();
    for (section, prefix) in [
        ("service", ""),
        ("cost", "cost"),
        ("efficiency", "efficiency"),
    ] {
        paths.extend(super::super::compare::numbers_of(&window, section, prefix).into_keys());
    }
    paths
}

#[test]
fn every_number_the_game_exposes_is_shown_or_hidden_with_a_reason() {
    let missing: Vec<String> = exposed()
        .into_iter()
        .filter(|path| find(path).is_none() && hidden(path).is_none())
        .collect();
    assert!(
        missing.is_empty(),
        "the game exposes numbers gates/benchmark/rows.json neither shows nor hides; add a row or \
         a hidden entry for each (docs/scale/benchmark-rows.md): {missing:?}"
    );
}

#[test]
fn every_row_and_every_hidden_entry_names_a_number_the_game_exposes() {
    let exposed = exposed();
    for known in known() {
        assert!(
            exposed.contains(&known.path),
            "{}: no such number in the game report",
            known.path
        );
    }
    for pattern in &table().hidden {
        assert!(
            exposed.iter().any(|path| matches(&pattern.path, path)),
            "{}: hides no number of the game report",
            pattern.path
        );
    }
}

#[test]
fn a_star_stands_for_any_run_of_characters() {
    assert!(matches("management.steward.*", "management.steward.orders"));
    assert!(matches(
        "arrival.*.samples",
        "arrival.order_to_arrival_ticks.samples"
    ));
    assert!(!matches(
        "arrival.*.samples",
        "arrival.order_to_arrival_ticks.p50"
    ));
    assert!(matches("cost.instructions", "cost.instructions"));
    assert!(!matches("cost.instructions", "cost.instructions.x"));
}

#[test]
fn a_hidden_number_must_say_why() {
    let text = r#"{"doc": "", "rows": [], "hidden": [{"path": "x", "why": " "}]}"#;
    assert!(parse(text).unwrap_err().contains("says why"));
}

#[test]
fn a_number_is_found_by_its_declaration_name() {
    let known = by_declaration("first-step-p95").expect("known");
    assert_eq!(known.path, "arrival.order_to_first_step_ticks.p95");
    assert_eq!(known.better, Better::Lower);
    assert!(by_declaration("nothing").is_none());
    assert_eq!(
        by_declaration("arrived").map(|known| known.better),
        Some(Better::Higher)
    );
}

#[test]
fn values_read_in_words() {
    assert_eq!(show("arrival.arrived_permille", Some(971.0)), "97.1%");
    assert_eq!(show("size.units", Some(12_345.0)), "12,345");
    assert_eq!(show("size.units", Some(0.0)), "0");
    assert_eq!(show("efficiency.per_arrival", Some(0.57)), "0.57");
    assert_eq!(show("efficiency.per_hit", Some(269.9)), "269.9");
    assert_eq!(show("size.units", None), "none");
    assert_eq!(show("planning.stuck", Some(6383.5)), "6,384");
    assert_eq!(
        show("arrival.order_to_arrival_ticks.p95", Some(59.5)),
        "59.5"
    );
}

#[test]
fn a_path_the_table_does_not_know_is_its_own_label() {
    assert_eq!(label("planning.approached"), "planning.approached");
    assert_eq!(label("arrival.orders_given"), "movement orders given");
    assert_eq!(better("planning.approached"), Better::Neither);
}

#[test]
fn grouping_keeps_the_sign() {
    assert_eq!(grouped(1_234_567), "1,234,567");
    assert_eq!(grouped(-1_234), "-1,234");
    assert_eq!(grouped(999), "999");
}

#[test]
fn the_floor_of_a_move_is_a_few_ticks_for_a_delay_and_ten_for_the_rest() {
    for path in [
        "arrival.order_to_arrival_ticks.p95",
        "arrival.order_to_first_step_ticks.p95",
        "planning.wait_p95_ticks_peak",
    ] {
        assert_eq!(floor(path), 3.0, "{path}");
    }
    for path in [
        "planning.expired",
        "planning.stuck",
        "planning.waiting_peak",
        "arrival.arrived_permille",
        "size.idle_villagers_permille",
        "economy.delivered_total",
    ] {
        assert_eq!(floor(path), 10.0, "{path}");
    }
}

#[test]
fn the_names_a_declaration_may_use_are_listed_in_the_order_of_the_table() {
    let names = declarable();
    assert_eq!(names.first(), Some(&"cost-per-arrival"));
    assert_eq!(names.len(), 26);
    assert!(names.contains(&"cost-per-unit"));
    for staged in [
        "crossed",
        "crossing-rate",
        "last-crossing",
        "still-inside",
        "first-blow",
        "neck-crossed",
        "neck-crossing-rate",
        "neck-still-inside",
    ] {
        assert!(names.contains(&staged), "{staged}");
    }
}
