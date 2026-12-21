//! The card of a seated Governor: its province, staffing against the design
//! capacity, its intent, and the King's four orders.
use super::*;
use aoe_protocol::{GovernorCommand, GovernorIntent, GovernorReport};

#[wasm_bindgen(
    inline_js = "export function governor_update(label, weights, held, province) { window.aoeGovernor?.update(label, weights, held, province); } export function governor_settings() { return window.aoeGovernor?.settings() ?? new Uint8Array(); }"
)]
extern "C" {
    fn governor_update(label: &str, weights: &[u8], held: bool, province: &str);
    fn governor_settings() -> Vec<u8>;
}

/// The own Town Center or Castle on screen and the Governor sitting in it.
fn seated(
    client: &Client,
) -> Option<(
    &aoe_protocol::GameplayBuildingState,
    &aoe_protocol::GarrisonUnitState,
)> {
    let building = super::super::production::selected(client).filter(|b| {
        b.player == owner(client)
            && b.construction == ConstructionState::Complete
            && matches!(b.kind, BuildingKind::TownCenter | BuildingKind::Castle)
    })?;
    let governor = building
        .garrison
        .iter()
        .find(|g| g.kind == UnitKind::Governor && g.hp > 0 && g.governor.is_some())?;
    Some((building, governor))
}

fn intent_text(intent: Option<GovernorIntent>) -> String {
    match intent {
        None => "own judgement".into(),
        Some(GovernorIntent::Focus([food, wood, gold, stone])) => {
            format!("focus food {food} wood {wood} gold {gold} stone {stone}")
        }
        Some(GovernorIntent::FoundTown(at)) => format!("founding a town near {}, {}", at.x, at.y),
        Some(GovernorIntent::TrainSteward(at)) => {
            format!("training a Steward at {}, {}", at.x, at.y)
        }
    }
}

/// Counts above the design capacity are reported as they are, never clipped.
pub(super) fn describe(r: GovernorReport) -> String {
    let held = if r.held_by_king {
        " · held by the King"
    } else {
        ""
    };
    format!(
        "Province {} · Stewards {}/{} · Vassal {}/{} · {}{held}",
        r.province,
        r.stewards,
        aoe_simulation::GOVERNOR_STEWARDS,
        r.vassals,
        aoe_simulation::GOVERNOR_VASSALS,
        intent_text(r.intent)
    )
}

pub(super) fn present(client: &Client) {
    let Some((_, governor)) = seated(client) else {
        governor_update("", &[], false, "");
        return;
    };
    let Some(report) = governor.governor else {
        return;
    };
    let weights = match report.intent {
        Some(GovernorIntent::Focus(weights)) => weights.to_vec(),
        _ => Vec::new(),
    };
    let province = super::province::describe(
        report,
        &client.village.buildings,
        &intent_text(report.intent),
    );
    governor_update(&describe(report), &weights, report.held_by_king, &province);
}

pub(super) fn hide() {
    governor_update("", &[], false, "");
}

/// Codes 3 to 6 and 14: set the focus mix, found a town at the clicked place, train a Steward
/// at the Town Center nearest it, release, and train a Steward at the named town of the
/// province (the province view's vacant seat).
pub(super) fn order(
    client: &mut Client,
    code: u32,
    town: u32,
    place: Option<aoe_core::WorldPosition>,
) {
    let Some((building, governor)) = seated(client) else {
        return;
    };
    let id = governor.id;
    let clicked = place.map(aoe_core::WorldPosition::tile_floor);
    let command = match code {
        3 => {
            let Ok(weights) = governor_settings().try_into() else {
                return;
            };
            GovernorCommand::Focus { weights }
        }
        4 => {
            let Some(near) = clicked else {
                return;
            };
            GovernorCommand::FoundTown { near }
        }
        5 => {
            let Some(clicked) = clicked else {
                return;
            };
            let Some(at) = client
                .village
                .buildings
                .iter()
                .filter(|b| b.player == owner(client) && b.kind == BuildingKind::TownCenter)
                .map(|b| b.footprint.min)
                .min_by_key(|at| {
                    let (dx, dy) = (i64::from(at.x - clicked.x), i64::from(at.y - clicked.y));
                    dx * dx + dy * dy
                })
            else {
                return;
            };
            GovernorCommand::TrainSteward { at }
        }
        14 => {
            let named = governor
                .governor
                .is_some_and(|r| r.towns.contains(&Some(EntityId(town))));
            let Some(at) = client
                .village
                .buildings
                .iter()
                .find(|b| b.id.0 == town && named && b.kind == BuildingKind::TownCenter)
                .map(|b| b.footprint.min)
            else {
                return;
            };
            GovernorCommand::TrainSteward { at }
        }
        _ => GovernorCommand::Release,
    };
    let message = aoe_protocol::GameplayClientMessage::GovernorOrder {
        sequence: client.next_sequence,
        governor_id: id,
        command,
    };
    super::super::orders::send(client, message);
}

#[cfg(test)]
#[path = "governor_tests.rs"]
mod tests;
