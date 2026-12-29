use super::{
    MapSource, Options, browser, http, procs,
    report::{self, Sample, TickRow},
    setup,
};
use clap::Parser;
use serde_json::json;

#[derive(Parser)]
pub(super) struct Cli {
    #[command(flatten)]
    options: Options,
}

pub(super) fn options(arguments: &[&str]) -> Options {
    Cli::parse_from(std::iter::once("scale-match").chain(arguments.iter().copied())).options
}

pub(super) fn row(tick: u64, total_us: u64, sim_us: u64, units: u64, missed: bool) -> TickRow {
    TickRow {
        tick,
        total_us,
        sim_us,
        late_us: 0,
        orders: 10,
        units,
        missed,
        phases_us: [0; 3],
        planning_us: 0,
    }
}

#[test]
fn defaults_describe_the_promised_scale() {
    let defaults = options(&[]);
    assert_eq!(defaults.players, 100);
    assert_eq!(defaults.humans, 1);
    assert_eq!(defaults.tiles, 16_000);
    assert_eq!(defaults.map, MapSource::Procedural);
    assert!((defaults.minutes - 20.0).abs() < f64::EPSILON);
}

#[test]
fn the_match_body_names_slots_rules_and_a_france_map() {
    let body = setup::match_body(&options(&["--players", "4", "--start-villagers", "30"])).unwrap();
    assert_eq!(body["slots"], json!(["human", "ai", "ai", "ai"]));
    assert_eq!(body["start_units"], json!({"villagers": 30, "militia": 0}));
    let map = &body["map"];
    // 16,000 two-metre tiles at 30:1 is 960 km of France.
    assert_eq!(map["requested_side_meters"], 960_000);
    assert_eq!(map["compression"]["numerator"], 30);
    assert_eq!(map["center_latitude_e7"], 466_000_000);
    let flat = setup::match_body(&options(&["--map", "flat", "--tiles", "500"])).unwrap();
    assert_eq!(flat["flat"]["tiles_per_side"], 500);
    assert!(flat.get("start_units").is_none());
    assert!(setup::match_body(&options(&["--map", "package"])).is_err());
    let late = setup::match_body(&options(&["--late-game", "--seed", "9"])).unwrap();
    assert_eq!(late["start_units"]["late_game"], true);
    assert_eq!(late["start_units"]["late_game_scale"], 100);
    assert_eq!(late["start_units"]["probe_army"], json!({}));
    assert_eq!(late["seed"], 9);
    let scaled = setup::match_body(&options(&["--late-game", "--scale", "4.1"])).unwrap();
    assert_eq!(scaled["start_units"]["late_game_scale"], 410);
    // `--scale` only shapes the late game.
    assert!(Cli::try_parse_from(["scale-match", "--scale", "2"]).is_err());
    // A new match's seat 0 can watch too, not only a saved game's human.
    let watched = options(&["--late-game", "--human-view", "200"]);
    assert_eq!(watched.human_view, Some(200));
    // Long benchmark runs: a named save, a quiet server, no scripted march.
    let bench = options(&[
        "--late-game",
        "--no-march",
        "--save-as",
        "bench5x",
        "--nice",
    ]);
    assert!(bench.no_march && bench.nice);
    assert_eq!(bench.save_as.as_deref(), Some("bench5x"));
    assert!(Cli::try_parse_from(["scale-match", "--no-march"]).is_err());
    assert!(Cli::try_parse_from(["scale-match", "--save-as", "a", "--save", "b"]).is_err());
}

#[test]
fn http_responses_parse_plain_and_chunked() {
    let plain = http::parse(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").unwrap();
    assert_eq!((plain.status, plain.body.as_slice()), (200, &b"{}"[..]));
    let chunked = http::parse(
        b"HTTP/1.1 400 Bad Request\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=1\r\nde\r\n0\r\n\r\n",
    )
    .unwrap();
    assert_eq!(
        (chunked.status, chunked.body.as_slice()),
        (400, &b"abcde"[..])
    );
    assert!(http::parse(b"HTTP/1.1 200 OK\r\n").is_err());
}

#[test]
fn reads_the_server_process_counters() {
    assert!(procs::process(std::process::id()).is_some());
}

#[test]
fn real_match_recording_is_an_explicit_browser_option() {
    let options = Cli::try_parse_from(["scale-match", "--browser", "--record-video"])
        .unwrap()
        .options;
    let args = browser::docker_args(
        &options,
        std::path::Path::new("/repo"),
        std::path::Path::new("/repo/reports/combat.json"),
    );
    assert!(args.contains(&"SCALE_RECORD_VIDEO=1".to_owned()));
}

#[test]
fn live_match_report_retains_combat_orders_and_hierarchy_phase_timings() {
    let rows = [1_000, 3_000].map(|combat| {
        TickRow::from_json(&json!([
            7, 30_000, 20_000, 0, 10, 1_000, 0, 0,
            {"orders": 2_000, "combat": combat, "hierarchy": 1_500}
        ]))
        .unwrap()
    });
    let window = report::window(&rows, 0.1, 20.0);
    assert_eq!(window["phases_ms"]["orders"]["p95_ms"], 2.0);
    assert_eq!(window["phases_ms"]["combat"]["p95_ms"], 3.0);
    assert_eq!(window["phases_ms"]["hierarchy"]["p95_ms"], 1.5);
}

#[test]
fn tick_rows_parse_and_summarise() {
    let parsed = TickRow::from_json(&json!([
        7, 30_000, 20_000, 0, 10, 1_000, 0, 0,
        {"orders": 0, "combat": 0, "hierarchy": 0}
    ]))
    .unwrap();
    assert_eq!(parsed, row(7, 30_000, 20_000, 1_000, false));
    assert!(TickRow::from_json(&json!([1, 2])).is_none());
    let rows: Vec<_> = (0..100)
        .map(|index| {
            row(
                index,
                40_000 + index * 200,
                30_000,
                1_000 + index,
                index % 10 == 0,
            )
        })
        .collect();
    let window = report::window(&rows, 5.0, 20.0);
    assert_eq!(window["ticks"], 100);
    assert_eq!(window["missed_ticks"], 10);
    assert_eq!(window["over_budget"], 49);
    assert_eq!(window["ticks_per_second"], 20.0);
    assert_eq!(window["realtime_factor"], 1.0);
    assert_eq!(window["units_first"], 1_000);
    assert_eq!(window["units_max"], 1_099);
    assert_eq!(window["advance_ms"]["p50_ms"], 30.0);
}

#[test]
fn the_timeline_keeps_every_sample() {
    let sample = Sample {
        seconds: 5.0,
        tick: 100,
        units: 2_000,
        server_cpu_cores: 1.5,
        server_rss_mib: 900,
    };
    let line = report::timeline(&[sample, sample]);
    assert_eq!(line.len(), 2);
    assert_eq!(line[0]["server_rss_mib"], 900);
}

#[test]
fn the_browser_container_gets_the_pinned_image_the_server_url_and_the_script() {
    let options = options(&["--browser", "--browser-minutes", "3"]);
    let args = browser::docker_args(
        &options,
        std::path::Path::new("/repo"),
        std::path::Path::new("/repo/out.json"),
    );
    assert!(args.contains(&"SCALE_BASE_URL=http://127.0.0.1:9100".to_owned()));
    assert!(args.contains(&"SCALE_SECONDS=180".to_owned()));
    assert!(args.contains(&"aoeworld/browser-tools:1.65.1".to_owned()));
    assert_eq!(args.last().map(String::as_str), Some(browser::SCRIPT));
    assert!(args.windows(2).any(|pair| pair == ["-w", "/repo/browser"]));
}

#[test]
fn saved_phase_sample_retains_issuer_counters_for_wall_minute_deltas() {
    let demand = json!({"reassignment_seconds": 10, "issuers": {"python_ai": {
        "orders": 25, "near_reissues": 4, "reassigned_10s": 3,
        "superseded": 2, "route_requests": 21, "route_searches": 19
    }}});
    let row = report::phase_minute(
        Some(json!({})),
        Some(json!({"order_demand": demand, "movers": 12, "units": 25})),
        60.0,
    );
    assert_eq!(row["routes"]["order_demand"], demand);
    assert_eq!(row["routes"]["movers"], 12);
    assert_eq!(row["routes"]["units"], 25);
}

#[test]
fn command_recording_requires_a_save_and_preserves_the_tick_limit() {
    assert!(
        Cli::try_parse_from(["scale-match", "--record-commands", ".cache/commands.jsonl"]).is_err()
    );
    let parsed = options(&[
        "--save",
        "owner.save",
        "--record-commands",
        ".cache/commands.jsonl",
        "--record-ticks",
        "7",
    ]);
    assert_eq!(parsed.record_ticks, 7);
    assert_eq!(
        parsed.record_commands.unwrap(),
        std::path::PathBuf::from(".cache/commands.jsonl")
    );
}
