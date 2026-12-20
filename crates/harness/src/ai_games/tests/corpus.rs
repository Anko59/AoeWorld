//! The labelled corpus (`aoe_ai::corpus`) finishes games on a river cut with distinct records
//! (#2409). The whole corpus on the real river cut is
//! `ai-games --corpus all --source-package <world>.json --cut river20 --seats 20`.
//!
//! Each canary's style is asserted decision by decision in `aoe-ai` (`tests::combat::corpus`),
//! not here. A game here may run at most 1200 ticks: the idle watchdog (2 minutes) trips on the
//! first two-minute gap in today's AI's orders, and in those 1200 ticks the seat's own decisions
//! change nothing a record shows (measured: the hoarder and the reference both bank 394, and
//! only 4 of the 33 result lines differ, the cadence variants). Style differences in finished
//! records wait for the watchdog fix filed under #2316.
use super::options;
use serde_json::Value;

/// The longest game before the idle watchdog's first possible trip.
const TICKS: u64 = 1200;

/// A synthetic 640-tile source with a river inside the cut: the corpus entry (seat 0) against
/// today's AI, one game per entry.
async fn play(which: &str) -> Vec<Value> {
    let dir = std::env::temp_dir().join("ai-games-corpus-test");
    std::fs::create_dir_all(&dir).unwrap();
    let hash = aoe_server::HeadlessMatch::store_square_package(&dir, 640, 3).unwrap();
    let mut batch = options(1, 2);
    batch.source_package = Some(dir.join(format!("{hash}.json")));
    batch.cut = Some("64,96,320,288".parse().unwrap());
    batch.corpus = Some(which.to_owned());
    batch.ticks = TICKS;
    batch.sample_ticks = 300;
    super::super::play_all(&batch)
        .await
        .unwrap()
        .iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[tokio::test]
async fn every_corpus_entry_finishes_a_river_cut_game_with_its_own_record() {
    let games = play("all").await;
    let entries = aoe_ai::corpus::configs().unwrap();
    assert_eq!(games.len(), entries.len());
    let mut hashes = std::collections::BTreeSet::new();
    let mut results = std::collections::BTreeSet::new();
    for (game, entry) in games.iter().zip(&entries) {
        assert!(game["cut"]["river_tiles"].as_u64().unwrap() > 0);
        assert_eq!(game["result"]["ended_at_tick"], TICKS);
        assert_eq!(game["candidates"][0]["name"], entry.name.as_str());
        hashes.insert(game["candidates"][0]["hash"].as_str().unwrap().to_owned());
        results.insert(game["result"].to_string());
    }
    // Every entry has its own candidate hash. In 1200 ticks the seats' own
    // decisions barely reach a record (4 distinct result lines at 61b93db2a,
    // 2 once #2406 merged), so this only proves the corpus is not one game
    // played 33 times; the style checks wait for longer games (#2413).
    assert_eq!(hashes.len(), games.len());
    assert!(results.len() >= 2, "{} distinct results", results.len());
    let canaries = games
        .iter()
        .filter(|game| game["candidates"][0]["code"].is_string())
        .count();
    assert_eq!(canaries, 5);
}
