use super::super::levels::{choices, players, requested, saved};
use super::*;
use crate::gameplay_match::{admin, saves};
use aoe_ai::levels::{Entry, LEVELS, Level, Play};
use aoe_core::PlayerId;
use aoe_sdk::{
    Event, World,
    program::{Orders, Player},
};
use serde_json::{Value, json};

static DECISIONS: AtomicUsize = AtomicUsize::new(0);

/// A made-up tournament winner that only counts its decisions.
struct Winner;

impl Player for Winner {
    fn decide(&mut self, _: &World, _: &[Event], _: &mut Orders) {
        DECISIONS.fetch_add(1, Ordering::SeqCst);
    }
}

fn winner() -> Box<dyn Player + Send + Sync> {
    Box::new(Winner)
}

const MADE_UP: &[Entry] = &[
    Entry {
        level: Level::Light,
        id: "default",
        name: "Today's AI",
        rating: 1500.0,
        uncertainty: 0.0,
        family: None,
        play: Play::Brain(aoe_ai::Config::default),
    },
    Entry {
        level: Level::Middle,
        id: "made-up-middle",
        name: "No better",
        rating: 1505.0,
        uncertainty: 20.0,
        family: None,
        play: Play::Brain(aoe_ai::Config::default),
    },
    Entry {
        level: Level::Heavy,
        id: "made-up-heavy",
        name: "Made up",
        rating: 1700.0,
        uncertainty: 20.0,
        family: None,
        play: Play::Player {
            decision_hz: 2.0,
            make: winner,
        },
    },
];

/// A server that plays its own AI and has the made-up levels.
fn levelled() -> AppState {
    let mut state = state(None);
    state.ai_runtime = crate::AiRuntime::Rust;
    Arc::get_mut(&mut state.skirmish).unwrap().ai_levels = MADE_UP;
    state
}

async fn listed(state: &AppState) -> Value {
    serde_json::to_value(status(state).await).unwrap()["levels"].clone()
}

#[tokio::test]
async fn levels_are_listed_only_when_there_are_two_to_choose_from() {
    let mut own = state(None);
    own.ai_runtime = crate::AiRuntime::Rust;
    assert_eq!(listed(&own).await, json!(["light", "middle"]));
    assert_eq!(status(&own).await.usual_level, Some("middle"));
    let mut made_up = levelled();
    assert_eq!(listed(&made_up).await, json!(["light", "heavy"]));
    assert_eq!(status(&made_up).await.usual_level, Some("light"));
    made_up.ai_runtime = crate::AiRuntime::Python;
    assert_eq!(listed(&made_up).await, Value::Null);
}

#[tokio::test]
async fn a_level_that_is_unknown_or_not_offered_is_refused_by_name() {
    let mut state = levelled();
    let hash = small_map(&state).await;
    let headers = controller(&state).await;
    let request = |names: &[Option<&str>]| {
        Json(StartRequest {
            map_hash: hash.clone(),
            opponents: 2,
            levels: Some(names.iter().map(|n| n.map(str::to_owned)).collect()),
            ..Default::default()
        })
    };
    let cases: [(&[Option<&str>], &str); 3] = [
        (
            &[Some("middle"), None],
            "the middle AI level is not available on this server (available: light, heavy)",
        ),
        (
            &[None, Some("brutal")],
            "unknown AI level \"brutal\": choose light, middle or heavy",
        ),
        (
            &[Some("heavy")],
            "give one AI level or null for each of the 2 opponents",
        ),
    ];
    for (names, why) in cases {
        let refused = start(State(state.clone()), headers.clone(), request(names)).await;
        assert_eq!(
            refused.err(),
            Some((StatusCode::BAD_REQUEST, why.to_owned()))
        );
    }
    assert_eq!(status(&state).await.phase, Phase::Idle);
    state.ai_runtime = crate::AiRuntime::Python;
    let refused = start(
        State(state.clone()),
        headers.clone(),
        request(&[Some("heavy"), None]),
    )
    .await;
    assert_eq!(refused.err().map(|e| e.0), Some(StatusCode::BAD_REQUEST));
}

/// Each player of the admin summary, as `(id, level, ai)`.
async fn summary(state: &AppState) -> Vec<(u64, Value, Value)> {
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-aoeworld-admin-token",
        HeaderValue::from_static("levels-secret"),
    );
    let Json(report) = admin::match_state(State(state.clone()), headers)
        .await
        .expect("summary");
    report["players"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["id"].as_u64().unwrap(),
                p["level"].clone(),
                p["ai"].clone(),
            )
        })
        .collect()
}

#[tokio::test]
async fn each_seat_plays_its_level_and_a_loaded_save_keeps_it() {
    let mut state = levelled();
    let directory = tempfile::tempdir().unwrap();
    state.map_package_directory = Some(directory.path().to_owned());
    state.match_admin_token = Some("levels-secret".into());
    let hash = small_map(&state).await;
    let headers = controller(&state).await;
    let request = Json(StartRequest {
        map_hash: hash,
        opponents: 2,
        levels: Some(vec![Some("heavy".to_owned()), None]),
        ..Default::default()
    });
    let _ = start(State(state.clone()), headers.clone(), request)
        .await
        .expect("started");
    until(&state, Phase::Ready).await;
    let service = state.gameplay.read().await.clone();
    let chosen = |service: &crate::GameplayService| {
        service
            .ai_choices()
            .into_iter()
            .map(|(player, entry)| (player, entry.map(|entry| entry.id)))
            .collect::<Vec<_>>()
    };
    let expected = vec![(PlayerId(1), Some("made-up-heavy")), (PlayerId(2), None)];
    assert_eq!(chosen(&service), expected);
    for _ in 0..2400 {
        if DECISIONS.load(Ordering::SeqCst) > 0 {
            break;
        }
        service.tick().await;
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(DECISIONS.load(Ordering::SeqCst) > 0, "the winner plays");
    let players = summary(&state).await;
    assert!(players.contains(&(0, Value::Null, Value::Null)));
    assert!(players.contains(&(1, json!("heavy"), json!("made-up-heavy"))));
    assert!(players.contains(&(2, Value::Null, json!("default"))));
    let Json(named) = players(State(state.clone())).await;
    assert_eq!(
        named,
        [
            json!({ "player": 1, "ai": "Made up" }),
            json!({ "player": 2, "ai": "Today's AI" })
        ]
    );
    let mut python = state.clone();
    python.ai_runtime = crate::AiRuntime::Python;
    assert!(players(State(python.clone())).await.0.is_empty());
    let unknown = summary(&python).await;
    assert!(unknown.iter().all(|(_, _, ai)| ai.is_null()));

    let folder = saves::directory(&state).expect("save directory");
    let card = service
        .save_game(folder, "Levels".to_owned())
        .await
        .expect("saved");
    assert_eq!(card.ai, [Some("made-up-heavy".to_owned()), None]);
    let resume = |levels| {
        Json(StartRequest {
            save: Some(card.id.clone()),
            levels,
            ..Default::default()
        })
    };
    let refused = start(
        State(state.clone()),
        headers.clone(),
        resume(Some(vec![None, None])),
    )
    .await;
    assert_eq!(
        refused.err(),
        Some((
            StatusCode::BAD_REQUEST,
            "a saved match already has its AI players".to_owned()
        ))
    );
    let _ = start(State(state.clone()), headers, resume(None))
        .await
        .expect("resumed");
    until(&state, Phase::Ready).await;
    let resumed = state.gameplay.read().await.clone();
    assert_ne!(resumed.world_id(), service.world_id());
    assert_eq!(chosen(&resumed), expected);
    state.skirmish.stop();
}

#[test]
fn the_mix_is_dealt_to_the_seats_that_ask_for_it_and_to_no_other() {
    const MIXED: &[Entry] = &[
        MADE_UP[0],
        Entry {
            id: "infantry",
            family: Some("infantry"),
            ..MADE_UP[1]
        },
        Entry {
            id: "cavalry",
            family: Some("cavalry"),
            ..MADE_UP[2]
        },
    ];
    let rust = crate::AiRuntime::Rust;
    assert_eq!(choices(MIXED), ["light", "heavy", "mix"]);
    let mut names = vec![Some("mix".to_owned()); 5];
    names[1] = Some("light".to_owned());
    let ask = |seed| -> Vec<_> {
        let seats = requested(MIXED, Some(&names), 5, false, (rust, seed)).unwrap();
        seats
            .into_iter()
            .map(|seat| seat.expect("an AI").id)
            .collect()
    };
    let seats = ask(3);
    assert_eq!(seats[1], "default");
    assert_eq!(seats.iter().filter(|id| **id == "infantry").count(), 2);
    assert_eq!(seats.iter().filter(|id| **id == "cavalry").count(), 2);
    assert_eq!(seats, ask(3));
    assert!((4..40).any(|seed| ask(seed) != seats), "the seed deals");
    // A server without two AIs for it offers no mix and refuses one.
    assert!(!choices(MADE_UP).contains(&"mix"));
    let refused = requested(MADE_UP, Some(&names), 5, false, (rust, 0));
    assert_eq!(
        refused.err().as_deref(),
        Some("the mix of the best AIs is not available on this server")
    );
}

#[test]
fn a_new_light_ai_plays_every_seat_without_a_level() {
    const BETTER: &[Entry] = &[Entry {
        id: "better-light",
        ..MADE_UP[0]
    }];
    let ask = |names: Option<&[Option<String>]>, resuming, runtime| {
        let seats = requested(BETTER, names, 2, resuming, (runtime, 0)).unwrap();
        seats.iter().map(|e| e.map(|e| e.id)).collect::<Vec<_>>()
    };
    let (rust, python) = (crate::AiRuntime::Rust, crate::AiRuntime::Python);
    assert_eq!(ask(None, false, rust), [Some("better-light"); 2]);
    let unchosen = [None, Some("light".to_owned())];
    let both = ask(Some(&unchosen), false, rust);
    assert_eq!(both, [Some("better-light"); 2]);
    // A saved game keeps the AIs it was played with, and Python hosts are their own.
    assert!(ask(None, true, rust).is_empty());
    assert!(ask(None, false, python).is_empty());
}

#[test]
fn a_saved_ai_the_server_no_longer_has_is_played_by_todays_with_a_warning() {
    let ids = [
        Some("made-up-heavy".to_owned()),
        None,
        Some("default".to_owned()),
    ];
    let (chosen, warning) = saved(LEVELS, &ids);
    let chosen: Vec<_> = chosen.iter().map(|e| e.map(|e| e.id)).collect();
    assert_eq!(chosen, [None, None, Some("default")]);
    assert_eq!(
        warning.as_deref(),
        Some("today's AI plays 1 saved AI players: this server no longer has their AI")
    );
    assert_eq!(saved(MADE_UP, &ids).1, None);
}
