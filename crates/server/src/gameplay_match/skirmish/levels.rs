//! The AI level of each opponent of a new or resumed game (docs/ai-league.md). A
//! level names an entry of the server's own list, never a program or a path.
use crate::AiRuntime;
use aoe_ai::levels::{self, Entry, TODAY};

/// The levels `GET /skirmish` lists, lightest first: nothing unless there are two to
/// choose from.
pub(super) fn choices(list: &'static [Entry]) -> Vec<&'static str> {
    let offered = levels::offered(list);
    if offered.len() < 2 {
        return Vec::new();
    }
    offered
        .into_iter()
        .map(|entry| entry.level.name())
        .collect()
}

/// The level a seat without one plays, where there are two to choose from.
pub(super) fn usual_choice(list: &'static [Entry]) -> Option<&'static str> {
    let usual = levels::usual(list)?;
    (!choices(list).is_empty()).then(|| usual.level.name())
}

/// The AI of each opponent of a new game, or why the request is refused. One without
/// a level plays the usual AI of this server.
pub(super) fn requested(
    list: &'static [Entry],
    names: Option<&[Option<String>]>,
    opponents: usize,
    resuming: bool,
    runtime: AiRuntime,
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
    names
        .iter()
        .map(|name| match name {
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
