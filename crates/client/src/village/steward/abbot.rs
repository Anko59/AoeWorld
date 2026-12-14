//! The card of a selected Abbot: its crew against the design capacity, the relics it carries,
//! its intent, and the King's four orders. Map-click targets come with the interface step of
//! the hierarchy (#1967); today an order names the nearest General or town.
use super::*;
use aoe_protocol::{AbbotCommand, AbbotIntent, AbbotStatus, HeroCard};

#[wasm_bindgen(
    inline_js = "export function abbot_update(label, held) { window.aoeAbbot?.update(label, held); }"
)]
extern "C" {
    fn abbot_update(label: &str, held: bool);
}

/// The selected own Abbot and its card.
fn selected(client: &Client) -> Option<(EntityId, AbbotStatus)> {
    let player = owner(client);
    let mut ids = client.selected.units.iter();
    let (Some(&id), None) = (ids.next(), ids.next()) else {
        return None;
    };
    client
        .units
        .get(&id)
        .filter(|u| u.player == player && u.kind == UnitKind::Abbot && u.hp > 0)?;
    client
        .village
        .players
        .iter()
        .find(|p| p.player == player)?
        .field_heroes
        .iter()
        .find_map(|hero| match (hero.id == id, hero.card) {
            (true, HeroCard::Abbot(card)) => Some((id, card)),
            _ => None,
        })
}

fn intent_text(intent: Option<AbbotIntent>) -> String {
    match intent {
        None => "own judgement: relics near it".into(),
        Some(AbbotIntent::AttachGeneral(general)) => format!("healing with General {}", general.0),
        Some(AbbotIntent::AttachTown(at)) => format!("serving the town at {}, {}", at.x, at.y),
        Some(AbbotIntent::CollectRelics) => "collecting relics where it stands".into(),
    }
}

pub(super) fn describe(card: AbbotStatus) -> String {
    let held = if card.held_by_king {
        " · held by the King"
    } else {
        ""
    };
    format!(
        "Abbot · Monks {}/{} · carrying {} · {}{held}",
        card.crew,
        aoe_protocol::MAX_ABBOT_CREW,
        card.carrying,
        intent_text(card.intent)
    )
}

pub(super) fn present(client: &Client) {
    match selected(client) {
        Some((_, card)) => abbot_update(&describe(card), card.held_by_king),
        None => abbot_update("", false),
    }
}

pub(super) fn hide() {
    abbot_update("", false);
}

fn nearest(
    from: aoe_core::WorldPosition,
    items: impl Iterator<Item = (aoe_core::WorldPosition, EntityId)>,
) -> Option<EntityId> {
    let key = |at: aoe_core::WorldPosition| {
        let (dx, dy) = (i64::from(at.x - from.x), i64::from(at.y - from.y));
        dx * dx + dy * dy
    };
    items
        .min_by_key(|&(at, id)| (key(at), id))
        .map(|(_, id)| id)
}

/// Codes 7 to 10: attach to the nearest General, attach to the nearest town, collect relics,
/// release.
pub(super) fn order(client: &mut Client, code: u32) {
    let Some((id, _)) = selected(client) else {
        return;
    };
    let (Some(abbot), player) = (client.units.get(&id).copied(), owner(client)) else {
        return;
    };
    let command = match code {
        7 => {
            let general = nearest(
                abbot.position,
                client
                    .units
                    .values()
                    .filter(|u| u.player == player && u.kind == UnitKind::General && u.hp > 0)
                    .map(|u| (u.position, u.id)),
            );
            let Some(general) = general else {
                return;
            };
            AbbotCommand::AttachGeneral { general }
        }
        8 => {
            let town = client
                .village
                .buildings
                .iter()
                .filter(|b| {
                    b.player == player
                        && b.construction == ConstructionState::Complete
                        && matches!(
                            b.kind,
                            BuildingKind::TownCenter
                                | BuildingKind::Castle
                                | BuildingKind::Monastery
                        )
                })
                .filter_map(|b| {
                    aoe_core::WorldPosition::from_tile_center(b.footprint.min)
                        .ok()
                        .map(|at| (at, b.footprint.min))
                })
                .min_by_key(|&(at, tile)| {
                    let (dx, dy) = (
                        i64::from(at.x - abbot.position.x),
                        i64::from(at.y - abbot.position.y),
                    );
                    (dx * dx + dy * dy, tile)
                });
            let Some((_, at)) = town else {
                return;
            };
            AbbotCommand::AttachTown { at }
        }
        9 => AbbotCommand::CollectRelics,
        _ => AbbotCommand::Release,
    };
    let message = aoe_protocol::GameplayClientMessage::AbbotOrder {
        sequence: client.next_sequence,
        abbot_id: id,
        command,
    };
    super::super::orders::send(client, message);
}

#[cfg(test)]
#[path = "abbot_tests.rs"]
mod tests;
