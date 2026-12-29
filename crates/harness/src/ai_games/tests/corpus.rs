//! Exercise the same candidates interface as individual games, including
//! every entry in the nightly tier (#2409).
//! Each canary's style is asserted decision by decision in `aoe-ai` (`tests::combat::corpus`),
//! not here. A game here is two minutes long, and in two minutes a seat's own decisions change
//! nothing its result shows (measured: the hoarder and the reference both bank 394). That an
//! entry plays with its own settings is read from the orders it gives.
use super::options;
use serde_json::Value;

/// Two minutes.
const TICKS: u64 = 1200;

/// A synthetic 640-tile source with a river inside the cut: the corpus entry (seat 0) against
/// today's AI, one game per entry.
async fn play(which: &str, record: Option<std::path::PathBuf>) -> Vec<Value> {
    let dir = tempfile::tempdir().unwrap();
    let hash = aoe_server::HeadlessMatch::store_square_package(dir.path(), 640, 3).unwrap();
    let mut batch = options(1, 2);
    batch.source_package = Some(dir.path().join(format!("{hash}.json")));
    batch.cut = Some("64,96,320,288".parse().unwrap());
    let seats = dir.path().join("candidates.json");
    batch.candidates = Some(seats.clone());
    batch.ticks = TICKS;
    batch.sample_ticks = 300;
    batch.record = record;
    let entries: Vec<Value> =
        serde_json::from_str(include_str!("../../../../ai/src/corpus/corpus.json")).unwrap();
    let mut games = Vec::new();
    for entry in entries
        .iter()
        .filter(|e| which == "all" || e["name"] == which)
    {
        std::fs::write(&seats, serde_json::json!([entry, {}]).to_string()).unwrap();
        let played = super::super::play_all(&batch).await.unwrap();
        assert_eq!(played.lines.len(), 1);
        games.push(serde_json::from_str(&played.lines[0]).unwrap());
    }
    games
}

/// Every order the entry `which` gives in its game, with the tick it was given at.
async fn orders(which: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("game");
    play(which, Some(folder.clone())).await;
    let rows = std::fs::read_to_string(folder.join("orders.jsonl")).unwrap();
    rows.lines()
        .map(|row| serde_json::from_str::<Value>(row).unwrap())
        .filter_map(|row| row.get("orders").cloned())
        .flat_map(|row| {
            let given = row["commands"].as_array().unwrap().clone();
            let own = given.into_iter().filter(|order| order["player"] == 0);
            own.map(move |order| format!("{} {order}", row["tick"]))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// `hz-1` decides half as often as the reference, so its orders differ from the first minute on. (An
/// entry that only attacks differently gives the reference's orders for as long.)
#[tokio::test]
async fn a_corpus_entry_plays_with_its_own_settings() {
    let (reference, own) = (orders("reference").await, orders("hz-1").await);
    assert!(!reference.is_empty() && !own.is_empty());
    assert_ne!(reference, own);
}

#[tokio::test]
async fn every_corpus_entry_finishes_a_river_cut_game_with_its_own_record() {
    let games = play("all", None).await;
    let entries = aoe_ai::corpus::configs().unwrap();
    assert_eq!(games.len(), entries.len());
    let mut hashes = std::collections::BTreeSet::new();
    for (game, entry) in games.iter().zip(&entries) {
        assert!(game["cut"]["river_tiles"].as_u64().unwrap() > 0);
        assert_eq!(game["result"]["ended_at_tick"], TICKS);
        assert_eq!(game["candidates"][0]["name"], entry.name.as_str());
        hashes.insert(game["candidates"][0]["hash"].as_str().unwrap().to_owned());
    }
    assert_eq!(hashes.len(), games.len());
    let canaries = games
        .iter()
        .filter(|game| game["candidates"][0]["code"].is_string())
        .count();
    assert_eq!(canaries, 5);
}
