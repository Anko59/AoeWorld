//! Made-up numbers live here only, never on the public site.
use super::{Row, measured, page, rows, with_older_slim};
use crate::site::look::Sheet;
use serde_json::{Value, json};

const NAME: &str = "Open battle, 200 a side, mixed kinds";

/// A file with one battle; `gap` is the gap of its judged figure.
fn file(sha: &str, at: &str, gap: f64) -> Value {
    let run = |watched: bool, lost: u64, won: u64| {
        json!({"place": 0, "layout": 0, "watched": watched, "ticks": 3600, "unit_ticks": 1_440_000,
            "figures": {"lost_a": lost, "won_a": won}})
    };
    json!({"schema": 1, "revision": format!("{sha}aaaabbbbccccddddeeeeffff00001111"), "when": at, "map": "084f3d5c99",
        "tick_hz": 10, "secret": "x", "scenarios": [{
        "id": "f1-200", "name": NAME, "what": "Two armies meet.", "places": 3, "layouts": 1, "path": "/home/x",
        "figures": [
            {"id": "lost_a", "label": "Men lost, side A", "unit": "men", "main": true,
             "watched": {"mean": 40.0, "spread": 2.0}, "unwatched": {"mean": 44.0, "spread": 1.0},
             "gap": 4.0, "gap_percent": gap, "chance": 1.5, "real": true},
            {"id": "won_a", "label": "Side A wins", "unit": "won",
             "watched": {"mean": 0.67, "spread": 0.5}, "unwatched": {"mean": 1.0, "spread": 0.0},
             "gap": 0.33, "gap_percent": 50.0, "chance": 0.6, "real": false}],
        "price": {"watched": {"instructions": 5000, "cpu_ns": 1800}, "unwatched": {"instructions": 800, "cpu_ns": 230}},
        "ends": {"place": 0, "from": [7123.0, 9000.0], "size": [48.0, 24.0],
            "watched": [[7123.5, 9000.5, "A"], [7170.9, 9023.9, "B"], [7300.0, 9100.0, "B"]], "unwatched": [[7123.5, 9000.5, "A"]]},
        "runs": [run(true, 40, 1), run(true, 38, 1), run(true, 42, 0), run(false, 44, 1), run(false, 46, 1), run(false, 42, 1)]}]})
}

fn day(sha: &str, day: u8, gap: f64) -> Vec<Row> {
    rows(&file(sha, &format!("2026-12-{day}T03:00:00Z"), gap))
}

#[test]
fn a_file_gives_one_row_per_scenario_with_known_fields_only() {
    let rows = day("200b5a49", 25, 10.0);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], json!("200b5a49|f1-200"));
    let text = serde_json::to_string(&rows).unwrap();
    for private in ["/home/x", "secret", "084f3d5c", "7123", "9000"] {
        assert!(!text.contains(private), "{private}");
    }
    let scenario = &measured(&rows)[0].scenario;
    assert_eq!((scenario.runs, scenario.units), (3, Some(400)));
    assert_eq!(scenario.game_minutes, Some(6.0));
    let lost = &scenario.figures[0];
    assert_eq!(
        (&lost.watched[..], lost.spread_pct),
        (&[40.0, 38.0, 42.0][..], Some(5.0))
    );
}

#[test]
fn men_are_counted_in_a_coarse_grid_and_those_outside_at_its_edge() {
    let rows = day("200b5a49", 25, 10.0);
    let places = measured(&rows).remove(0).scenario.places.unwrap();
    assert_eq!((places.columns, places.rows), (24, 12));
    assert_eq!(
        (places.watched[0].side.as_str(), places.watched[0].cells[0]),
        ("A", 1)
    );
    assert_eq!(places.watched[1].cells.last(), Some(&2));
    assert_eq!(places.unwatched.len(), 1);
}

#[test]
fn a_scenario_that_cannot_be_shown_is_left_out() {
    let broken = |path: &str, value: Value| {
        let mut file = file("200b5a49", "2026-12-25T03:00:00Z", 10.0);
        *file.pointer_mut(path).unwrap() = value;
        rows(&file).is_empty()
    };
    assert!(!broken("/map", json!("other")));
    assert!(broken("/scenarios/0/figures", json!([])));
    assert!(broken("/scenarios/0/name", json!("")));
    assert!(broken("/scenarios/0/what", json!("x".repeat(500))));
    assert!(broken("/schema", json!(2)));
    assert!(broken("/revision", json!("dev")));
    assert!(broken("/when", json!("today")));
}

#[test]
fn a_fight_played_once_is_shown_without_a_judgement_and_with_processor_time() {
    let mut file = file("200b5a49", "2026-12-25T03:00:00Z", 10.0);
    let one = &mut file["scenarios"][0];
    one["id"] = json!("save-f1");
    one["runs"] = json!([]);
    for at in 0..2 {
        one["figures"][at]["real"] = Value::Null;
        one["figures"][at]["watched"]["spread"] = Value::Null;
    }
    one["price"]["watched"]["instructions"] = Value::Null;
    let html = page::body(&rows(&file), &mut Sheet::default());
    assert!(html.contains("Too few runs to judge") && html.contains("verdict unknown"));
    assert!(html.contains("Fights of a played game"));
    assert!(html.contains("1,800 nanoseconds of processor time"));
}

#[test]
fn a_figure_some_runs_never_reach_shows_the_means_its_gap_compares() {
    // Of two starts one never arrives when watched: the runner compares the other.
    let mut file = file("200b5a49", "2026-12-25T03:00:00Z", -9.2);
    let one = &mut file["scenarios"][0];
    one["figures"][0]["watched"]["mean"] = json!(278.5);
    one["figures"][0]["unwatched"]["mean"] = json!(253.0);
    for (at, lost) in [(0, 293.0), (1, 264.0), (3, 257.0), (4, 249.0), (5, 59.0)] {
        one["runs"][at]["figures"]["lost_a"] = json!(lost);
    }
    one["runs"][2]["figures"]
        .as_object_mut()
        .unwrap()
        .remove("lost_a");
    let html = page::body(&rows(&file), &mut Sheet::default());
    assert!(
        html.contains("<b>279</b>")
            && html.contains("<b>253</b>")
            && html.contains("<small>men</small>")
    );
    assert!(html.contains("only 2 of 3 watched and 3 of 3 unseen runs have this number"));
    // The other figure has a number from every run.
    assert_eq!(html.matches("runs have this number").count(), 1);
}

#[test]
fn scenes_stand_in_the_order_of_the_issue_and_by_size() {
    let mut file = file("200b5a49", "2026-12-25T03:00:00Z", 10.0);
    let one = file["scenarios"][0].clone();
    file["scenarios"] = ["save-f1", "f1-1000", "m1-100", "f1-200", "e1"]
        .map(|id| {
            let mut scene = one.clone();
            scene["id"] = json!(id);
            scene
        })
        .to_vec()
        .into();
    let html = page::body(&rows(&file), &mut Sheet::default());
    let ids: Vec<&str> = html
        .split(r#"<details class="scene" id=""#)
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    assert_eq!(ids, ["e1", "m1-100", "f1-200", "f1-1000", "save-f1"]);
}

#[test]
fn the_row_shows_the_judged_difference_and_the_price_stays_in_the_details() {
    let html = page::body(&day("200b5a49", 25, 10.0), &mut Sheet::default());
    let row = html.split("<summary>").nth(1).unwrap();
    let row = row.split("</summary>").next().unwrap();
    assert!(row.contains(NAME) && row.contains("Men lost, side A"));
    assert!(row.contains("<b>40</b>") && row.contains("<b>44</b>"));
    assert!(row.contains("A little off") && !row.contains("50.0%"));
    assert!(row.contains("width:90.91%") && row.contains("width:100.00%"));
    assert!(!html.contains("<circle") && !html.contains("Normal spread"));
    assert!(html.contains("16% of watched cost"));
    assert!(html.contains("<b>2 of 3</b>") && html.contains("<b>3 of 3</b>"));
    assert!(html.contains("Where the men stand at the end"));
    assert!(html.contains("Bigger squares mean more units."));
    assert!(html.contains("starts with the second measurement"));
}

#[test]
fn the_newest_measurement_is_shown_and_the_older_ones_make_the_chart() {
    let mut stored = day("200b5a49", 25, 10.0);
    let kept = with_older_slim(&stored, day("300b5a49", 26, 7.0));
    assert_eq!(kept.len(), 2);
    let old = &measured(&kept)[0].scenario;
    assert!(old.places.is_none());
    assert_eq!(old.figures[0].watched, vec![40.0]);
    assert_eq!(old.figures[0].gap_pct, Some(10.0));
    stored = kept;
    let mut sheet = Sheet::default();
    let html = page::body(&stored, &mut sheet) + &sheet.block(&Default::default());
    assert_eq!(html.matches("<details").count(), 1);
    assert!(html.contains("The gap over time") && html.contains("300b5a49"));
    assert!(html.contains("+7.0%") && html.contains("200b5a49 · Men lost, side A: +10.0%"));
    // Read again, the same file changes nothing.
    let again = with_older_slim(&stored, day("300b5a49", 26, 7.0));
    assert_eq!(again, stored[1..].to_vec());
}

#[test]
fn names_of_a_file_are_text_on_the_page() {
    let mut file = file("200b5a49", "2026-12-25T03:00:00Z", 10.0);
    file["scenarios"][0]["name"] = json!("<script>x</script>");
    file["scenarios"][0]["ends"]["watched"][0][2] = json!("<b>A");
    let html = page::body(&rows(&file), &mut Sheet::default());
    assert!(!html.contains("<script>x") && !html.contains("<b>A"));
}

#[test]
fn the_overview_compares_verdicts_and_zero_is_a_real_baseline() {
    let mut stored = day("100b5a49", 24, 21.0);
    stored.extend(day("200b5a49", 25, 10.0));
    let render = |data: &[Row]| page::body(data, &mut Sheet::default());
    assert!(render(&stored).contains("400 ↑"));
    let mut current = file("300b5a49", "2026-12-26T03:00:00Z", 50.0);
    let figure = &mut current["scenarios"][0]["figures"][0];
    figure["gap_percent"] = Value::Null;
    figure["watched"]["mean"] = json!(0);
    stored.extend(rows(&current));
    assert!(render(&stored).contains("400 ↓"));
    assert!(render(&stored).contains("verdict wrong"));
    current["scenarios"][0]["figures"][0]["real"] = json!(false);
    assert!(render(&rows(&current)).contains("verdict same"));
}

#[test]
fn the_source_night_and_ground_belong_to_the_scene_only() {
    let mut current = file("300b5a49", "2026-12-26T03:00:00Z", 5.0);
    let scene = &mut current["scenarios"][0];
    scene["kind"] = json!("landing");
    scene["night"] = json!("2026-12-24");
    scene["ends"]["ground"] = json!("gwfrss".repeat(48));
    let render = |file: &Value| page::body(&rows(file), &mut Sheet::default());
    let html = render(&current);
    assert!(html.contains("<h2>Ships</h2>") && html.contains("Night of 2026-12-24"));
    assert_eq!(html.matches("class=\"land-w\"").count(), 96);
    current["scenarios"][0]["ends"]["ground"] = json!("private");
    current["scenarios"][0]["night"] = json!("/home/secret");
    let html = render(&current);
    assert!(!html.contains("class=\"land-w\"") && !html.contains("secret"));
    assert!(html.contains("Measured 2026-12-26"));
}

#[test]
fn night_cuts_show_independent_starts_in_their_own_group() {
    for (kind, group) in [
        ("uphill", "Fights"),
        ("reinforced", "Fights"),
        ("combined", "Fights"),
        ("trade", "Ships"),
    ] {
        let mut current = file("300b5a49", "2026-12-26T03:00:00Z", 5.0);
        let scene = &mut current["scenarios"][0];
        scene["id"] = json!(kind);
        scene["kind"] = json!(kind);
        scene["starts"] = json!(2);
        let html = page::body(&rows(&current), &mut Sheet::default());
        assert!(html.contains(&format!("<h2>{group}</h2>")));
        assert!(html.contains("2 starts"));
    }
}
