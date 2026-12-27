//! The AI level of each opponent of a new or resumed game (docs/ai-league.md). A
//! level names an entry of the server's own list, never a program or a path. `mix`
//! gives the seat one of the AIs of the mix, spread evenly by the seed of the game.
use crate::{AiRuntime, AppState};
use aoe_ai::levels::{self, Entry, TODAY, TODAY_NAME};
use axum::{Json, extract::State};
use serde_json::{Value, json};

/// What a request calls the mix.
const MIX: &str = "mix";

/// The levels `GET /skirmish` lists, lightest first and the mix last: nothing unless
/// there are two to choose from.
pub(super) fn choices(list: &'static [Entry]) -> Vec<&'static str> {
    let mut names: Vec<_> = levels::offered(list)
        .into_iter()
        .map(|entry| entry.level.name())
        .collect();
    if !levels::mix(list).is_empty() {
        names.push(MIX);
    }
    if names.len() < 2 { Vec::new() } else { names }
}

/// The names of the AIs of the mix.
pub(super) fn mix_names(list: &'static [Entry]) -> Vec<&'static str> {
    levels::mix(list)
        .into_iter()
        .map(|entry| entry.name)
        .collect()
}

/// `GET /skirmish/players`: the name of the AI that plays each AI seat of this match,
/// for the scoreboard. The Python hosts are programs of their own: they have none.
pub(super) async fn players(State(state): State<AppState>) -> Json<Vec<Value>> {
    if state.ai_runtime != AiRuntime::Rust {
        return Json(Vec::new());
    }
    let service = state.gameplay.read().await.clone();
    let seats = service.ai_choices().into_iter();
    let named = seats.map(|(player, entry)| {
        let name = entry.map_or(TODAY_NAME, |entry| entry.name);
        json!({ "player": player.0, "ai": name })
    });
    Json(named.collect())
}

/// The level a seat without one plays, where there are two to choose from.
pub(super) fn usual_choice(list: &'static [Entry]) -> Option<&'static str> {
    let usual = levels::usual(list)?;
    (!choices(list).is_empty()).then(|| usual.level.name())
}

/// The AI of each opponent of a new game, or why the request is refused. One without
/// a level plays the usual AI of this server; `seed` deals the seats of the mix.
pub(super) fn requested(
    list: &'static [Entry],
    names: Option<&[Option<String>]>,
    opponents: usize,
    resuming: bool,
    (runtime, seed): (AiRuntime, u64),
) -> Result<Vec<Option<&'static Entry>>, String> {
    let usual = levels::usual(list).filter(|entry| entry.id != TODAY);
    let Some(names) = names else {
        let own = !resuming && runtime == AiRuntime::Rust;
        return Ok(vec![usual; if own { opponents } else { 0 }]);
    };
    if resuming {
        return Err("a saved match already has its AI players".into());
    }
    if runtime != AiRuntime::Rust {
        return Err("AI levels need the server's own AI players (AOE_AI_RUNTIME=rust)".into());
    }
    if names.len() != opponents {
        return Err(format!(
            "give one AI level or null for each of the {opponents} opponents"
        ));
    }
    let mixed = names.iter().flatten().filter(|name| *name == MIX).count();
    let mut dealt = levels::deal(list, mixed, seed).into_iter();
    names
        .iter()
        .map(|name| match name {
            Some(name) if name == MIX => {
                let entry = dealt.next();
                let missing = "the mix of the best AIs is not available on this server";
                entry.map(Some).ok_or_else(|| missing.to_owned())
            }
            Some(name) => levels::resolve(list, name).map(Some),
            None => Ok(usual),
        })
        .collect()
}

/// The AI each seat of a saved game had, found again by its id, with a warning when
/// this server no longer has one of them: today's AI plays that seat.
pub(super) fn saved(
    list: &'static [Entry],
    ids: &[Option<String>],
) -> (Vec<Option<&'static Entry>>, Option<String>) {
    let mut lost = 0;
    let chosen = ids
        .iter()
        .map(|id| {
            let id = id.as_deref()?;
            let found = list.iter().find(|entry| entry.id == id);
            lost += usize::from(found.is_none() && id != TODAY);
            found
        })
        .collect();
    let warning = (lost > 0).then(|| {
        format!("today's AI plays {lost} saved AI players: this server no longer has their AI")
    });
    (chosen, warning)
}
