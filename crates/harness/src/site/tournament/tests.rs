use super::{publish, read, summary};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn candidate(root: &Path, id: &str, extra: Value) {
    let mut one = json!({"id": id, "name": id.to_uppercase(), "family": "raiders", "idea": "Raid early.",
        "kind": "rewrite", "parents": [], "created": "2026-12-22T20:00:00Z", "state": "active",
        "author": {"cli": "claude", "model": "model-a", "effort": "high", "input_tokens": 5900, "cached_tokens": 5000, "output_tokens": 100}});
    for (key, value) in extra.as_object().unwrap() {
        one[key] = value.clone();
    }
    let dir = root.join("candidates").join(id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("candidate.json"), one.to_string()).unwrap();
}

fn lines(root: &Path, name: &str, rows: &[Value]) {
    let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
    fs::write(root.join(name), text).unwrap();
}

fn game(id: &str, seats: &[&str], places: &[u32]) -> Value {
    json!({"id": id, "round": 1, "finished": "2026-12-22T21:00:00+00:00", "stage": "ffa4",
        "map": {"name": "Rhine valley"}, "seed": 1, "seats": seats, "places": places,
        "end": "cap", "game_minutes": 40.0, "failed": [], "replay": "/home/someone/game.rec"})
}

/// Old (900), its child (1000), a second child of another agent (1300) and one that never built.
fn tournament(root: &Path) {
    candidate(
        root,
        "old",
        json!({"kind": "reference", "family": "reference", "author": null}),
    );
    candidate(
        root,
        "child",
        json!({"parents": ["old"], "cost": {"server_load": 1.3, "server_load_per_unit": 1.1, "thread_of_199": 0.2}}),
    );
    candidate(
        root,
        "strong",
        json!({"parents": ["old", "child"], "author": {"cli": "codex", "model": "model-b"}}),
    );
    candidate(
        root,
        "broken",
        json!({"state": "failed", "why": "Did not build, see /home/someone/build.log or a@b.org"}),
    );
    // Not in order of rating, as the tournament writes them.
    let rows: Vec<Value> = [("child", 1000.0), ("old", 900.0), ("strong", 1300.0)]
        .iter()
        .map(|(id, rating)| json!({"id": id, "rating": rating, "error": 40.0, "games": 9, "wins": 3}))
        .collect();
    fs::write(
        root.join("ratings.json"),
        json!({"updated": "2026-12-22T21:00:00Z", "round": 1, "rows": rows}).to_string(),
    )
    .unwrap();
    let mut g1 = game("g1", &["old", "child"], &[2, 1]);
    g1["engine"] = json!("a".repeat(40));
    g1["realms"] = json!(["Cologne", "Düsseldorf"]);
    lines(
        root,
        "games.jsonl",
        &[
            g1,
            game("g2", &["old", "child", "strong"], &[1, 1, 3]),
            game("g3", &["old", "strong"], &[1, 2]),
        ],
    );
    lines(
        root,
        "history.jsonl",
        &[
            json!({"time": "2026-12-22T20:10:00Z", "id": "child", "rating": 1500.0, "error": 300.0, "games": 1}),
            json!({"time": "2026-12-22T20:30:00Z", "id": "child", "rating": 1050.0, "error": 60.0, "games": 6}),
            json!({"time": "2026-12-22T20:30:00Z", "id": "strong", "rating": 1200.0, "error": 60.0, "games": 6}),
        ],
    );
}

fn results(root: &Path) -> summary::Results {
    summary::summarise(
        &read::read(root, "someone").unwrap(),
        "2026-12-22T21:05:00Z",
    )
}

#[test]
fn an_agent_is_judged_by_its_typical_ai_and_by_the_gain_on_the_parent() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    let agents = results(dir.path()).agents;
    let names: Vec<&str> = agents.iter().map(|a| a.name.as_str()).collect();
    // The game's own AI is nobody's work.
    assert_eq!(names, ["model-b", "model-a"]);
    let (b, a) = (&agents[0], &agents[1]);
    assert_eq!((a.written, a.alive, a.unplayable, a.rated), (2, 1, 1, 1));
    assert_eq!(
        (a.typical, a.gain, a.gain_of),
        (Some(1000.0), Some(100.0), 1)
    );
    assert_eq!(a.tokens, Some(2000));
    // Two rated parents: the gain is over the better one.
    assert_eq!(
        (b.best, b.gain, b.tokens),
        (Some(1300.0), Some(300.0), None)
    );
}

#[test]
fn the_ai_of_a_guest_names_him_and_his_commit() {
    let dir = tempfile::tempdir().unwrap();
    candidate(
        dir.path(),
        "g_ann",
        json!({"author": {"cli": "guest", "model": "GPT-6", "by": "ann"}, "commit": "5874691b"}),
    );
    candidate(dir.path(), "ours", json!({"written_on": "abc123"}));
    let shown = serde_json::to_value(results(dir.path())).unwrap();
    let of = |id: &str| {
        let mut ais = shown["ais"].as_array().unwrap().iter();
        ais.find(|ai| ai["id"] == id).unwrap().clone()
    };
    assert_eq!(
        (&of("g_ann")["by"], &of("g_ann")["commit"]),
        (&json!("ann"), &json!("5874691b"))
    );
    assert_eq!(of("ours")["written_on"], "abc123");
    assert!(of("ours").get("by").is_none());
}

#[test]
fn places_against_each_opponent_are_counted_from_the_games() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    let all = results(dir.path());
    let child = all.ais.iter().find(|ai| ai.id == "child").unwrap();
    let published = serde_json::to_value(child).unwrap();
    assert_eq!(
        (
            &published["server_load"],
            &published["server_load_per_unit"]
        ),
        (&json!(1.3), &json!(1.1))
    );
    let row = |id: &str, games, ahead, level| summary::Against {
        id: id.into(),
        games,
        ahead,
        level,
    };
    assert_eq!(child.against, [row("old", 2, 1, 1), row("strong", 1, 1, 0)]);
    let g1 = all.games.iter().find(|g| g.id == "g1").unwrap();
    assert_eq!(g1.engine, Some("a".repeat(40)));
    assert_eq!(g1.realms, ["Düsseldorf", "Cologne"]);
    let g3 = all.games.iter().find(|g| g.id == "g3").unwrap();
    assert_eq!(g3.places, [("old".to_owned(), 1), ("strong".to_owned(), 2)]);
    assert!(
        g3.notable.as_ref().unwrap().contains("400 points"),
        "{:?}",
        g3.notable
    );
    let g2 = all.games.iter().find(|g| g.id == "g2").unwrap();
    assert_eq!(g2.notable.as_deref(), Some("The two best AIs met."));
}

#[test]
fn a_game_counts_once_against_an_opponent_however_many_seats_each_holds() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    // Mean places: old 2, child 3.
    let seats = ["old", "child", "old", "child"];
    lines(
        dir.path(),
        "games.jsonl",
        &[game("g1", &seats, &[1, 2, 3, 4])],
    );
    let all = results(dir.path());
    let old = all.ais.iter().find(|ai| ai.id == "old").unwrap();
    assert_eq!(old.against.len(), 1);
    let row = &old.against[0];
    assert_eq!((row.games, row.ahead, row.level), (1, 1, 0));
}

#[test]
fn only_the_two_highest_ratings_make_a_meeting_of_the_best() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    let duels = [
        game("low", &["child", "old"], &[1, 2]),
        game("top", &["strong", "child"], &[1, 2]),
    ];
    lines(dir.path(), "games.jsonl", &duels);
    let all = results(dir.path());
    let note = |id: &str| {
        all.games
            .iter()
            .find(|g| g.id == id)
            .unwrap()
            .notable
            .clone()
    };
    assert_eq!(note("low"), None);
    assert_eq!(note("top").as_deref(), Some("The two best AIs met."));
}

#[test]
fn an_ai_retired_as_a_near_copy_after_playing_did_work() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    candidate(
        dir.path(),
        "child",
        json!({"parents": ["old"], "state": "duplicate"}),
    );
    candidate(dir.path(), "copy", json!({"state": "duplicate"}));
    let agents = results(dir.path()).agents;
    let a = agents.iter().find(|a| a.name == "model-a").unwrap();
    // `broken` and `copy` never played; `child` did.
    assert_eq!((a.written, a.alive, a.unplayable, a.rated), (3, 0, 2, 1));
}

#[test]
fn an_ai_that_crashed_in_its_trial_games_did_not_work() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    candidate(
        dir.path(),
        "child",
        json!({"parents": ["old"], "state": "failed"}),
    );
    let agents = results(dir.path()).agents;
    let a = agents.iter().find(|a| a.name == "model-a").unwrap();
    // `broken` never played; `child` played nine games before it was given up.
    assert_eq!((a.written, a.unplayable), (2, 2));
}

#[test]
fn secrets_are_removed_wherever_they_stand_in_a_word() {
    let clean = |text: &str| read::clean(text, "someone");
    assert_eq!(
        clean("Authorization: Bearer abc.def now"),
        "Authorization: Bearer […] now"
    );
    assert_eq!(
        clean("KEY=sk-proj-1 token=ghp_a --out=/var/x"),
        "[…] […] […]"
    );
    assert_eq!(
        clean("Attacks at 5:30, then booms and/or walls."),
        "Attacks at 5:30, then booms and/or walls."
    );
}

#[test]
fn a_family_curve_starts_when_a_rating_has_settled() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    let all = results(dir.path());
    let raiders = all.families.iter().find(|f| f.name == "raiders").unwrap();
    // Not the untested 1500 of the first game; both rows of one moment make one point.
    assert_eq!(raiders.curve.len(), 1);
    assert_eq!((raiders.curve[0].1, raiders.best), (1200.0, Some(1300.0)));
}

#[test]
fn nothing_private_and_no_foreign_link_is_published() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    let video = |url: &str| json!({"game": "g1", "url": url, "picture": url, "title": "The raid", "ais": ["child"], "added": "2026-12-22T22:00:00Z"});
    lines(
        dir.path(),
        "videos.jsonl",
        &[
            video("https://github.com/user-attachments/assets/55baf38b-ef82"),
            video("https://example.org/film.webm"),
            video("https://github.com/user-attachments/assets/a/../../x"),
            json!({"url": "https://github.com/user-attachments/assets/66", "picture": "https://example.org/still.png"}),
        ],
    );
    let all = results(dir.path());
    assert_eq!(all.videos.len(), 2);
    let text = serde_json::to_string(&all).unwrap();
    for private in ["someone", "/home", "b.org", "example.org", "game.rec"] {
        assert!(!text.contains(private), "{private} in {text}");
    }
    assert!(text.contains("Did not build, see […] or […]"), "{text}");
    let commit = publish::commit_body("tree", "2026-12-22T21:05:00Z");
    assert_eq!(commit["parents"], json!([]));
    assert_eq!(commit["author"]["name"], "aoe-ai-tournament");
    assert_eq!(commit["author"], commit["committer"]);
}

#[test]
fn a_line_being_written_is_skipped_and_an_empty_directory_gives_empty_results() {
    let dir = tempfile::tempdir().unwrap();
    assert!(results(dir.path()).ais.is_empty());
    tournament(dir.path());
    let path = dir.path().join("games.jsonl");
    let mut text = fs::read(&path).unwrap();
    // Cut inside the two bytes of an accented letter.
    text.extend_from_slice(b"{\"id\": \"g4\", \"map\": {\"name\": \"Orl\xc3");
    fs::write(&path, text).unwrap();
    let records = read::read(dir.path(), "someone").unwrap();
    assert_eq!((records.games.len(), records.skipped), (3, 1));
}

#[test]
fn the_live_state_is_published_clean_and_one_odd_entry_costs_only_itself() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    let status = json!({"state": "running", "round": 1, "now": "2 games running",
        "mutators": [
            {"id": "r1_004", "name": "DeepSeek", "job": "improve", "brief": "see /home/someone/x", "from": ["old", "../old"], "usd": 0.4},
            {"id": "r1_005", "minutes": "many"}],
        "waiting": [{"id": "child", "state": "new", "why": "waiting for its first test"}],
        "costs": [{"name": "DeepSeek", "on": true, "usd": 0.4, "cap_usd": 4}, {"name": "Codex", "on": true, "usd": 0, "cap_usd": null}],
        "final": {"round": 2, "result_by": "2026-12-25T05:00:00Z", "ais": ["old", "../old"], "games": 12, "of_games": 75},
        "postponed": "none", "patches": ["Build /tmp/private"], "limits": ["Every realm plays the same civilization."]});
    fs::write(dir.path().join("status.json"), status.to_string()).unwrap();
    let published = serde_json::to_value(results(dir.path())).unwrap();
    let live = &published["status"];
    assert_eq!(live["state"], "running");
    assert_eq!(live["mutators"].as_array().unwrap().len(), 1);
    assert_eq!(live["mutators"][0]["brief"], "see […]");
    assert_eq!(live["mutators"][0]["from"], json!(["old"]));
    assert_eq!(live["waiting"][0]["why"], "waiting for its first test");
    assert_eq!(live["costs"][0]["cap_usd"], 4.0);
    assert!(live["costs"][1]["cap_usd"].is_null());
    assert_eq!(live["patches"][0], "Build […]");
    assert_eq!(live["postponed"], json!([]));
    assert_eq!(
        live["final"],
        json!({"round": 2, "result_by": "2026-12-25T05:00:00Z", "ais": ["old"], "games": 12, "of_games": 75})
    );
    assert_eq!(
        live["limits"][0],
        "Every realm plays the same civilization."
    );
    // A final of an odd shape costs only itself.
    let odd = json!({"state": "running", "final": {"round": "two"}});
    fs::write(dir.path().join("status.json"), odd.to_string()).unwrap();
    let published = serde_json::to_value(results(dir.path())).unwrap();
    assert_eq!(published["status"]["state"], "running");
    assert!(published["status"]["final"].is_null());
}

#[test]
fn the_finals_are_published_clean_and_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    assert!(results(dir.path()).finals.is_empty());
    let row = |id: &str, stronger: bool| {
        json!({"id": id, "name": id.to_uppercase(), "author": "model-a", "own": 0.556,
        "today": 0.443, "chance_first": 0.97, "lead": 0.113, "range": [0.048, 0.177], "starts": 300, "stronger_than_today": stronger})
    };
    let last = json!({"title": "Final", "ended": "2026-12-23T14:31:07Z", "games": 61, "chosen": "The best, see /home/someone/x", "measure": "Fitness", "changes": ["see /home/someone/x"],
        "all_starts": [row("child", true), row("../old", true), {"id": "strong", "range": "wide"}],
        "worst_third_of_starts": [row("child", false)]});
    let write = |name: &str, text: String| fs::write(dir.path().join(name), text).unwrap();
    write("final-round-10.json", last.to_string());
    write("final-round-9.json", last.to_string());
    write("final-round-11.json", "{\"games\": 6".into());
    write("final-round-x.json", last.to_string());
    let published = serde_json::to_value(results(dir.path())).unwrap();
    let finals = published["finals"].as_array().unwrap();
    let rounds: Vec<_> = finals.iter().map(|f| f["round"].as_u64()).collect();
    assert_eq!(rounds, [Some(10), Some(9)]);
    assert_eq!(finals[0]["chosen"], "The best, see […]");
    assert_eq!(finals[0]["changes"][0], "see […]");
    let rows = finals[0]["all_starts"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (&rows[0]["lead"], &rows[0]["range"][1]),
        (&json!(0.113), &json!(0.177))
    );
    assert_eq!(
        finals[0]["worst_third_of_starts"][0]["stronger_than_today"],
        false
    );
}

#[test]
fn an_ai_shows_how_it_does_in_each_kind_of_game_and_a_bad_kind_costs_only_itself() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    let row = |id: &str, rating: f64, by_kind: Value| {
        let mut one = json!({"id": id, "rating": rating, "error": 40.0, "games": 9});
        one["by_kind"] = by_kind;
        one
    };
    let kinds = json!({"land-20": [5, 0.099, 0.66], "water-50": [0, 0, 0], "/home/someone/x": [1, 0, 2],
        "land-50": null, "water-20": ["many", 0.1, 1], "land-save": [3]});
    let rows = [
        row("child", 1000.0, kinds),
        row("old", 900.0, json!("none")),
        row("strong", 1300.0, Value::Null),
        json!({"id": "broken", "rating": 800.0, "games": 1}),
    ];
    let levels = json!({"heavy": "strong", "quick": "child", "middle": null, "huge": "old"});
    let file = json!({"rows": rows, "best_of_level": levels, "best_of_load": {"light": "old"}});
    fs::write(dir.path().join("ratings.json"), file.to_string()).unwrap();
    // Three kinds of `child` and all of `old`.
    let records = read::read(dir.path(), "someone").unwrap();
    assert_eq!((records.ratings.rows.len(), records.skipped), (4, 4));
    let published = serde_json::to_value(results(dir.path())).unwrap();
    let of = |id: &str| {
        let mut ais = published["ais"].as_array().unwrap().iter();
        ais.find(|ai| ai["id"] == id).unwrap().clone()
    };
    let shown = json!([{"kind": "[…]", "starts": 1, "times": 2.0},
        {"kind": "land-20", "starts": 5, "times": 0.66}]);
    assert_eq!(of("child")["kinds"], shown);
    let best = json!([["quick", "child"], ["heavy", "strong"]]); // known ones, the cheapest first
    assert_eq!(published["best_of_level"], best);
    assert_eq!(published["best_of_load"], json!([["light", "old"]]));
    assert_eq!(of("child")["thread_of_199"], 0.2);
    for (id, rating) in [("old", 900.0), ("strong", 1300.0), ("broken", 800.0)] {
        assert_eq!(of(id)["kinds"], json!([]), "{id}");
        assert_eq!(of(id)["rating"], rating, "{id}");
    }
}

#[test]
fn a_game_says_whether_there_was_water_to_cross_and_which_save_it_started_from() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    let with = |id: &str, water: Value, from_minute: Value| {
        let mut one = game(id, &["old", "child"], &[2, 1]);
        one["map"]["water"] = water;
        one["from_minute"] = from_minute;
        one
    };
    lines(
        dir.path(),
        "games.jsonl",
        &[
            game("older", &["old", "child"], &[2, 1]),
            with("wet", json!(true), json!(90)),
            with("dry", json!(false), json!(0)),
            with("odd", json!("some"), json!("late")),
        ],
    );
    let published = serde_json::to_value(results(dir.path())).unwrap();
    let games = published["games"].as_array().unwrap();
    assert_eq!(games.len(), 4);
    let of = |id: &str| {
        let one = games.iter().find(|one| one["id"] == id).unwrap();
        (one.get("water").cloned(), one.get("from_minute").cloned())
    };
    assert_eq!(of("older"), (None, None));
    assert_eq!(of("wet"), (Some(json!(true)), Some(json!(90.0))));
    assert_eq!(of("dry"), (Some(json!(false)), None));
    assert_eq!(of("odd"), (None, None));
}

#[test]
fn the_kinds_of_games_are_published_and_an_odd_one_costs_only_itself() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    let status = json!({"state": "running", "regraded": "2026-12-25T22:04:00Z", "settings": [
        {"setting": "ffa20-90", "realms": 20, "minutes": 90, "core_seconds": 762, "gain": null, "games": 97, "learned": true},
        {"setting": "duel", "realms": 2, "minutes": null, "core_seconds": 73, "games": 136, "learned": null, "from_save": 60, "wide": true},
        {"setting": "ffa100-360", "realms": 99, "minutes": 360, "games": 4, "nightly": true},
        {"setting": "ffa50-90", "realms": "fifty"}, {"setting": "new"}, null]});
    fs::write(dir.path().join("status.json"), status.to_string()).unwrap();
    let published = serde_json::to_value(results(dir.path())).unwrap();
    assert_eq!(published["status"]["state"], "running");
    assert_eq!(published["status"]["regraded"], "2026-12-25T22:04:00Z");
    let shown = json!([
        {"realms": 20, "minutes": 90.0, "core_seconds": 762.0, "games": 97, "learned": true, "from_save": false, "wide": false, "nightly": false},
        {"realms": 2, "minutes": null, "core_seconds": 73.0, "games": 136, "learned": false, "from_save": true, "wide": true, "nightly": false},
        {"realms": 99, "minutes": 360.0, "core_seconds": null, "games": 4, "learned": false, "from_save": false, "wide": false, "nightly": true}]);
    assert_eq!(published["status"]["settings"], shown);
}

#[test]
fn a_trial_duel_is_listed_but_counts_for_nothing_and_a_practice_game_counts() {
    let dir = tempfile::tempdir().unwrap();
    tournament(dir.path());
    let mut trial = game("g1", &["strong", "child"], &[1, 2]);
    trial["purpose"] = json!("trial");
    let mut ranked = game("g2", &["strong", "child"], &[2, 1]);
    ranked["purpose"] = json!("league");
    let mut practice = game("g3", &["strong", "old"], &[1, 2]);
    practice["purpose"] = json!("practice");
    lines(dir.path(), "games.jsonl", &[trial, ranked, practice]);
    let all = results(dir.path());
    assert_eq!((all.games_played, all.ranked_games), (3, 2));
    let strong = all.ais.iter().find(|ai| ai.id == "strong").unwrap();
    let child = strong.against.iter().find(|row| row.id == "child").unwrap();
    assert_eq!((child.games, child.ahead), (1, 0));
    let shown = all.games.iter().find(|g| g.id == "g1").unwrap();
    assert_eq!(shown.notable, None);
}

mod chapters;
mod trends;
