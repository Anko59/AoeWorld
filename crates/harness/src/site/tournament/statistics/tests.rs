use super::*;
use serde_json::{Value, json};

fn write(path: std::path::PathBuf, value: &Value) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, value.to_string()).unwrap();
}

fn summary(id: &str, day: &str, civ: Value) -> Value {
    json!({
        "id": id, "finished": format!("{day}T10:00:00Z"), "stage": "ffa20", "purpose": "league",
        "map": {"name": "Hill", "package": "abcdefgh1", "cut": [0, 0, 16, 16]}, "seed": 1,
        "minutes": 10.0, "alive": [2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1], "at": [0, 5, 10],
        "census": [{"Villager": 6}, {"Villager": 9, "Longbowman": 3}, {"Longbowman": 5, "Castle": 1}],
        "kills": [0, 2, 4], "own": ["Longbowman"],
        "seats": [
            {"ai": "a", "civ": civ, "place": 1, "army": 5, "soldier_minutes": 8, "own_minutes": 8,
             "start": [1, 2]},
            {"ai": "b", "place": 2, "out": 5.0},
        ],
        "events": {"trained": {"Longbowman": {"0": 3}, "Archer": {"5": 2}},
                   "lost": {"Archer": 1, "Crossbowman": 1},
                   "duels": {"Longbowman>Archer": 1, "Crossbowman>Longbowman": 1}, "private": 1},
    })
}

#[test]
fn days_civilisations_and_starts_add_up() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path();
    let folder = from.join("statistics");
    write(
        folder.join("g1.json"),
        &summary("g1", "2026-01-01", json!("Britons")),
    );
    let mut second = summary("g2", "2026-01-02", Value::Null);
    second["seats"][0].as_object_mut().unwrap().remove("start");
    second.as_object_mut().unwrap().remove("events");
    write(folder.join("g2.json"), &second);
    let mut trial = summary("g3", "2026-01-02", Value::Null);
    trial["purpose"] = json!("trial");
    write(folder.join("g3.json"), &trial);
    write(
        folder.join("maps/abcdefgh-0-0-16-16.json"),
        &json!({"name": "Hill", "cut": [0, 0, 16, 16], "water": ["01"]}),
    );
    write(
        from.join("candidates/a/candidate.json"),
        &json!({"id": "a", "name": "Ann /home/x", "secret": "x"}),
    );
    let text = build(from).unwrap().unwrap();
    let data: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(data["days"], json!(["2026-01-01", "2026-01-02"]));
    assert_eq!(data["by_day"][0]["civ_games"], 1);
    assert_eq!(data["by_day"][1]["games"], 1, "a trial is not ranked");
    assert_eq!(data["by_day"][1]["logs"], 0);
    assert_eq!(data["by_day"][0]["ends"]["60"], json!([1, 1]));
    assert_eq!(data["by_day"][0]["alive"], 1);
    assert_eq!(data["civs"].as_array().unwrap().len(), 1);
    assert_eq!(data["civs"][0]["days"][0][3], 1.0, "one rival beaten");
    assert_eq!(
        data["ais"],
        json!([{"name": "Ann […]", "days": [[0, 1, 8, 8]]}])
    );
    let spot = &data["places"][0]["starts"][0];
    assert_eq!(
        spot["days"].as_array().unwrap().len(),
        2,
        "the same seed starts on the same spot"
    );
    let kinds = data["kinds"].as_array().unwrap();
    let longbow = kinds.iter().find(|k| k["name"] == "Longbowman").unwrap();
    assert_eq!(
        (&longbow["group"], &longbow["own"], &longbow["cost"]),
        (&json!("land"), &json!(true), &Value::Null)
    );
    assert!(
        kinds
            .iter()
            .any(|k| k["name"] == "Castle" && k["group"] == "building")
    );
    // An upgraded unit counts with the first of its line, which alone has the price paid.
    let number = kinds.iter().position(|k| k["name"] == "Archer").unwrap();
    let units = data["balance"]["units"].as_array().unwrap();
    let archers = units.iter().find(|u| u["kind"] == number).unwrap();
    assert_eq!(
        (&archers["trained"], &archers["lost"], &archers["kills"]),
        (&json!(2), &json!(2), &json!(1))
    );
    let price = kinds[number]["cost"].as_u64().unwrap();
    assert_eq!(archers["spent"], 2 * price);
    assert!(!text.contains("private") && !text.contains("secret"));
}

#[test]
fn no_summaries_publish_nothing() {
    let dir = tempfile::tempdir().unwrap();
    assert!(build(dir.path()).unwrap().is_none());
}
