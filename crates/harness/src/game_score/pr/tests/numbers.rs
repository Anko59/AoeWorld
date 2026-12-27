use super::*;

#[test]
fn literal_counters_need_a_row_or_a_reason_before_compilation() {
    let source = r#"fn counters() {
        // counters.insert("comment".to_owned(), 0);
        counters.insert("population_stalls".to_owned(), 1);
        counters.insert(format!("column_{key}"), 2);
    }"#;
    let mut counters = Counters::default();
    counters.visit_file(&syn::parse_file(source).unwrap());
    assert_eq!(counters.0, ["counters.population_stalls"]);
    let mut rows = Rows::default();
    assert!(rows.check_paths(counters.0.clone()).is_err());
    rows.hidden.push(Hidden {
        path: "counters.*".into(),
        why: "fixture".into(),
    });
    rows.check_paths(counters.0).unwrap();
}

#[test]
fn the_committed_rows_parse_in_cost_effect_timing_order_with_instructions_first() {
    let rows = parse(ROWS).unwrap();
    assert!(
        rows.rows
            .windows(2)
            .all(|pair| pair[0].kind <= pair[1].kind)
    );
    assert_eq!(rows.rows[0].kind, Kind::Cost);
    assert_eq!(rows.rows[0].path, "cost.counted.per_tick");
}

#[test]
fn judged_effects_need_declarations_and_unique_names_and_paths() {
    let mut data: serde_json::Value = serde_json::from_str(ROWS).unwrap();
    let row = &mut data["rows"].as_array_mut().unwrap()[0];
    row["path"] = "counters.example".into();
    row["better"] = "lower".into();
    assert!(parse(&data.to_string()).unwrap_err().contains("eight-seed"));
    data["rows"][0]["declare"] = "cost-per-arrival".into();
    assert!(
        parse(&data.to_string())
            .unwrap_err()
            .contains("duplicate declaration")
    );
    data["rows"][0]["declare"] = "example".into();
    data["rows"][0]["path"] = "size.units".into();
    assert!(
        parse(&data.to_string())
            .unwrap_err()
            .contains("duplicate benchmark path")
    );
}

/// Every number a window of the game report holds, as the comment's paths: a window with a choke,
/// a battle and every issuer, so no optional part is missing.
fn exposed() -> Vec<String> {
    use crate::game_score::{
        counters::{Begun, ISSUERS, IssuerTotals},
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
    let mut world = aoe_simulation::GameWorld::new(
        aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap(),
    )
    .unwrap();
    // One soldier gives the per-seat waste counters a seat to report.
    world
        .spawn_kind(
            aoe_core::PlayerId(1),
            aoe_simulation::UnitKind::Militia,
            aoe_core::WorldPosition::new(64 * 1024 + 512, 64 * 1024 + 512),
        )
        .unwrap();
    service.counters = world.counters();
    service
        .counters
        .extend(Begun::after(std::iter::empty()).counters());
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
                .chain([
                    crate::game_score::profile::OTHER.to_owned(),
                    crate::game_score::profile::LIBRARY.to_owned(),
                ])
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
    table().check_paths(exposed()).unwrap();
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
    assert!(matches("arrival.*.samples", "arrival.march_ticks.samples"));
    assert!(!matches("arrival.*.samples", "arrival.march_ticks.p50"));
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
    assert_eq!(
        show("arrival.marches_arrived_permille", Some(971.0)),
        "97.1%"
    );
    assert_eq!(show("size.units", Some(12_345.0)), "12,345");
    assert_eq!(show("size.units", Some(0.0)), "0");
    assert_eq!(show("efficiency.per_arrival", Some(0.57)), "0.57");
    assert_eq!(show("efficiency.per_hit", Some(269.9)), "269.9");
    assert_eq!(show("size.units", None), "none");
    assert_eq!(show("planning.stuck", Some(6383.5)), "6,384");
    assert_eq!(show("arrival.march_ticks.p95", Some(59.5)), "59.5");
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
        "arrival.march_ticks.p95",
        "arrival.order_to_first_step_ticks.p95",
        "planning.wait_p95_ticks_peak",
    ] {
        assert_eq!(floor(path), 3.0, "{path}");
    }
    for path in [
        "planning.expired",
        "planning.stuck",
        "planning.waiting_peak",
        "arrival.marches_arrived_permille",
        "size.idle_villagers_permille",
        "economy.delivered_total",
    ] {
        assert_eq!(floor(path), 10.0, "{path}");
    }
}

#[test]
fn the_names_a_declaration_may_use_are_listed_in_the_order_of_the_table() {
    let names = declarable();
    assert_eq!(names.first(), Some(&"cost.counted.per_tick_per_unit"));
    assert!(names.contains(&"cost-per-arrival"));
    assert_eq!(names.len(), 27);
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
