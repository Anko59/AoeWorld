use super::super::levels::{players, saved};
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
    let known = summary(&state).await;
    assert!(known.contains(&(0, Value::Null, Value::Null)));
    assert!(known.contains(&(1, json!("heavy"), json!("made-up-heavy"))));
    assert!(known.contains(&(2, Value::Null, json!("default"))));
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
