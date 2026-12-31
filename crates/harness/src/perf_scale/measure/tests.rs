use super::table::{self, Reports};
use serde_json::{Value, json};

fn report(median: f64, hash: &str, counters: Value) -> Value {
    json!({"runs": [{
        "total_instructions_per_tick": {"p50": median, "mean": median * 1.5},
        "phases_instructions": {"movement": {"p50": median / 2.0, "mean": median}, "combat": {"p50": 1e8, "mean": 2e8}},
        "combat_quality": {"hits": 100, "kills_in_window": 40},
        "movement_progress": {"arrived_units": 900},
        "counters": counters,
        "final_hash": hash,
    }]})
}

#[test]
fn the_table_compares_base_and_head_and_checks_determinism() {
    let base = report(2.46e9, "aaaaaaaaaaaaaaaa", json!({}));
    let head = report(1.23e9, "bbbbbbbbbbbbbbbb", json!({"groups_visited": 7}));
    let six = report(1.3e9, "bbbbbbbbbbbbbbbb", json!({}));
    let text = table::render(
        1797,
        ("af1309464af9", "745d7bb8a123"),
        &Reports {
            base: &base,
            head: &head,
            head_six: &six,
        },
        &["groups_visited".to_owned()],
    );
    assert!(
        text.contains("| instructions per tick, median | 2,460 M | 1,230 M | -50.0% |"),
        "{text}"
    );
    assert!(
        text.contains("| guard: kills | 40 | 40 | 0 |")
            || text.contains("| guard: kills | 40 | 40 | +0.0% |"),
        "{text}"
    );
    assert!(
        text.contains("| counters.groups_visited | — | 7 | — |"),
        "{text}"
    );
    assert!(
        text.contains("`bbbbbbbbbbbb` at 6 workers: deterministic"),
        "{text}"
    );
    let none = json!({"runs": [{"final_hash": "x"}], "instructions_counted": false});
    let text = table::render(
        1,
        ("a", "b"),
        &Reports {
            base: &none,
            head: &none,
            head_six: &none,
        },
        &["held_battles".to_owned()],
    );
    assert!(text.contains("not counted on this host"), "{text}");
    assert!(text.contains("(held_battles): neither revision"), "{text}");
    assert!(!text.contains("| counters.held_battles"), "{text}");
    let other = report(1.3e9, "cccccccccccccccc", json!({}));
    let text = table::render(
        1,
        ("a", "b"),
        &Reports {
            base: &base,
            head: &head,
            head_six: &other,
        },
        &[],
    );
    assert!(text.contains("not deterministic"), "{text}");
}

#[test]
fn a_plan_names_its_counters_once_in_order() {
    let body = "Guard `counters.held_battles` and counters.ride_refused_route_wait; counters.held_battles again. counters. alone";
    assert_eq!(
        table::named_counters(body),
        ["held_battles", "ride_refused_route_wait"]
    );
}

#[test]
fn an_old_base_gets_hard_linked_inputs_in_a_fresh_tree() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("inputs");
    std::fs::create_dir_all(dir.join("pkg/saves")).unwrap();
    std::fs::write(dir.join("pkg/saves/a.save"), "save").unwrap();
    std::fs::write(dir.join("rec.jsonl"), "rec").unwrap();
    let tree = temp.path().join("base");
    std::fs::create_dir_all(&tree).unwrap();
    let inputs = super::Inputs {
        save: dir.join("pkg/saves/a.save"),
        package: dir.join("pkg"),
        recording: dir.join("rec.jsonl"),
        dir,
    };
    let seen = super::visible(&tree, &inputs).unwrap();
    assert_eq!(seen.dir, tree.join(".cache/measure/inputs"));
    assert_eq!(std::fs::read_to_string(&seen.save).unwrap(), "save");
    assert_eq!(std::fs::read_to_string(&seen.recording).unwrap(), "rec");
    assert!(seen.package.is_dir());
}

#[test]
fn the_merge_base_gets_the_catalogue_a_save_names_or_is_not_measured() {
    let folder = tempfile::tempdir().unwrap();
    let (root, base) = (folder.path().join("head"), folder.path().join("base"));
    let save = folder.path().join("a.save");
    let lend = |card: Value| {
        std::fs::write(save.with_extension("json"), card.to_string()).unwrap();
        super::lend_catalogue(&root, &base, &save)
    };
    std::fs::create_dir_all(root.join("local-assets")).unwrap();
    std::fs::write(root.join("local-assets/civilisations.json"), "made up").unwrap();
    let named = || json!({"civilisations": {"catalogue": "made up", "seats": []}});
    lend(json!({})).unwrap();
    assert!(!base.exists(), "a general save takes nothing");
    assert!(
        lend(named())
            .unwrap_err()
            .contains("older than civilisations")
    );
    std::fs::create_dir_all(base.join("gates/benchmark")).unwrap();
    std::fs::write(base.join("gates/benchmark/civilisations.blake3"), "").unwrap();
    lend(named()).unwrap();
    let lent = base.join("local-assets/civilisations.json");
    assert_eq!(std::fs::read_to_string(lent).unwrap(), "made up");
}
