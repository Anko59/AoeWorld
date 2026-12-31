use super::*;

#[test]
fn full_ranked_games_count_once_per_engine_and_size() {
    let dir = tempfile::tempdir().unwrap();
    let mut rows = Vec::new();
    let mut measurements = Vec::new();
    for i in 0..204 {
        let mut row = game(&format!("game-{i}"), &["reference", "other"], &[2, 1]);
        row["purpose"] = json!("league");
        row["engine"] = json!("a".repeat(40));
        let mut observation = json!({
            "ticks": 600,
            "rows": {"size.villagers": i, "untold": 55}
        });
        match i {
            0 => row["map"]["name"] = json!("Hill"),
            201 => row["engine"] = json!("b".repeat(40)),
            202 => {
                row["seats"] = json!(["reference", "other", "third"]);
                row["places"] = json!([1, 2, 3]);
            }
            203 => row["purpose"] = json!("trial"),
            _ => {}
        }
        for key in ["id", "engine"] {
            observation[key] = row[key].clone();
        }
        observation["map"] = row["map"]["name"].clone();
        observation["ais"] = row["seats"].clone();
        observation["size"] = json!(row["seats"].as_array().unwrap().len());
        measurements.push(observation);
        rows.push(row);
    }
    let mut bad = rows[0].clone();
    bad["id"] = json!("unmeasured");
    let mut mismatch = measurements[0].clone();
    mismatch["id"] = bad["id"].clone();
    mismatch["engine"] = json!("c".repeat(40));
    measurements.push(mismatch);
    rows.push(bad);
    lines(dir.path(), "games.jsonl", &rows);
    lines(dir.path(), "observations.jsonl", &measurements);
    let data = serde_json::to_value(results(dir.path())).unwrap();
    let groups = data["trends"]["versions"].as_array().unwrap();
    assert_eq!(groups.len(), 3);
    let main = groups.iter().find(|g| g["games"] == 201).unwrap();
    assert_eq!(main["maps"], 2);
    assert_eq!(
        main["rows"]["size.villagers"]["q"],
        json!([0.0, 50.0, 100.0, 150.0, 200.0])
    );
    assert!(!data.to_string().contains("untold"));
    assert_eq!(data["games"].as_array().unwrap().len(), 200);
}

#[test]
fn the_page_reads_what_the_results_carry_and_nothing_unregistered() {
    use crate::site::tournament::observations::TOLD;
    let page = include_str!("../page/trends.js");
    let registered: std::collections::BTreeSet<_> = crate::game_score::pr::numbers::labels()
        .map(|(path, _)| path)
        .collect();
    for path in TOLD {
        assert!(registered.contains(path), "{path} is no benchmark row");
        assert!(page.contains(&format!("'{path}'")), "{path} is not shown");
    }
    let read = page
        .split('\'')
        .filter(|word| word.contains('.') && registered.contains(word));
    for path in read {
        assert!(TOLD.contains(&path), "{path} is not in the results");
    }
}
