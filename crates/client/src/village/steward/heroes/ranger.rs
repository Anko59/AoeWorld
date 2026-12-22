//! The card of a selected Ranger: its crew against the design capacity, the enemies it sees,
//! its intent, and the King's three orders. Map-click targets come with the interface step of
//! the hierarchy (#1967); today an order names the place where the Ranger stands.
use super::*;
use aoe_protocol::{RangerCommand, RangerIntent, RangerStatus};

#[wasm_bindgen(
    inline_js = "export function ranger_update(label, held) { window.aoeRanger?.update(label, held); }"
)]
extern "C" {
    fn ranger_update(label: &str, held: bool);
}

fn selected(client: &Client) -> Option<(EntityId, RangerStatus)> {
    match selected_card(client, UnitKind::Ranger)? {
        (id, HeroCard::Ranger(card)) => Some((id, card)),
        _ => None,
    }
}

fn intent_text(intent: Option<RangerIntent>) -> String {
    match intent {
        None => "own judgement: scouts stay near it".into(),
        Some(RangerIntent::Sweep(at)) => format!("sweeping around {}, {}", at.x, at.y),
        Some(RangerIntent::Watch(at)) => format!("watching {}, {}", at.x, at.y),
    }
}

pub(super) fn describe(card: RangerStatus) -> String {
    let held = if card.held_by_king {
        " · held by the King"
    } else {
        ""
    };
    let seen = match card.last_sighting {
        Some(at) if card.sighted == 0 => format!("none in sight, last at {}, {}", at.x, at.y),
        Some(at) => format!("{} in sight, nearest at {}, {}", card.sighted, at.x, at.y),
        None => "no enemy seen".into(),
    };
    format!(
        "Ranger · Scouts {}/{} · {seen} · {}{held}",
        card.crew,
        aoe_protocol::MAX_RANGER_CREW,
        intent_text(card.intent)
    )
}

pub(super) fn present(client: &Client) {
    match selected(client) {
        Some((_, card)) => ranger_update(&describe(card), card.held_by_king),
        None => ranger_update("", false),
    }
}

pub(super) fn hide() {
    ranger_update("", false);
}

/// Codes 11 to 13: sweep around the clicked place, watch it, release.
pub(super) fn order(client: &mut Client, code: u32, place: Option<aoe_core::WorldPosition>) {
    let Some((id, _)) = selected(client) else {
        return;
    };
    let at = place.map(aoe_core::WorldPosition::tile_floor);
    let command = match (code, at) {
        (11, Some(at)) => RangerCommand::Sweep { at },
        (12, Some(at)) => RangerCommand::Watch { at },
        _ => RangerCommand::Release,
    };
    let message = aoe_protocol::GameplayClientMessage::RangerOrder {
        sequence: client.next_sequence,
        ranger_id: id,
        command,
    };
    super::super::super::orders::send(client, message);
}

#[cfg(test)]
#[path = "ranger_tests.rs"]
mod tests;
