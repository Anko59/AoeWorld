//! What a seated Governor's province view shows (Overview seats, Details table). The server names
//! the province's towns and Castle; each Steward's own report and the Vassal's report are read
//! from the owner's buildings, so the numbers move with every building update.
use aoe_protocol::{
    BuildingKind, ConstructionState, GameplayBuildingState, GovernorReport, StewardWait, UnitKind,
};
use serde_json::{Value, json};

fn wait(wait: StewardWait) -> &'static str {
    match wait {
        StewardWait::Growing => "training villagers",
        StewardWait::Census => "counting units",
        StewardWait::Full => "villager limit reached",
        StewardWait::NoTownCenter => "no Town Center",
        StewardWait::Food => "short of food",
        StewardWait::Population => "needs housing",
        StewardWait::Paused => "training is off",
    }
}

fn town(b: &GameplayBuildingState) -> Value {
    let steward = b
        .garrison
        .iter()
        .find(|g| g.kind == UnitKind::Steward && g.hp > 0);
    let report = steward.and_then(|g| g.steward);
    json!({
        "id": b.id.0,
        "x": b.footprint.min.x,
        "y": b.footprint.min.y,
        "complete": b.construction == ConstructionState::Complete,
        "queueFree": b.production_queue.is_empty(),
        "training": b.queued_units().any(|kind| kind == UnitKind::Steward),
        "seated": steward.is_some(),
        "managed": report.map(|r| r.managed),
        "residents": report.map(|r| r.residents),
        "cap": report.map(|r| r.cap),
        "weights": report.map(|r| r.weights),
        "wait": report.map(|r| wait(r.wait)),
    })
}

fn vassal(b: &GameplayBuildingState) -> Value {
    let seated = b
        .garrison
        .iter()
        .find(|g| g.kind == UnitKind::Vassal && g.hp > 0);
    let report = seated.and_then(|g| g.vassal);
    json!({
        "castle": b.id.0,
        "seated": seated.is_some(),
        "training": b.queued_units().any(|kind| kind == UnitKind::Vassal),
        "queueFree": b.production_queue.is_empty(),
        "crew": report.map(|r| r.military),
        "completed": report.map(|r| r.completed),
        "total": report.map(|r| r.total),
        "next": report.and_then(|r| r.next).map(|kind| format!("{kind:?}")),
    })
}

/// The province view as the JSON `window.aoeGovernor.update` takes.
pub(super) fn describe(
    report: GovernorReport,
    buildings: &[GameplayBuildingState],
    order: &str,
) -> String {
    let find = |id| buildings.iter().find(|b| b.id == id && b.hp > 0);
    let towns: Vec<_> = report
        .towns
        .iter()
        .flatten()
        .filter_map(|&id| find(id))
        .filter(|b| b.kind == BuildingKind::TownCenter)
        .map(town)
        .collect();
    let castle = report
        .castle
        .and_then(find)
        .filter(|b| b.kind == BuildingKind::Castle);
    json!({
        "province": report.province,
        "order": order,
        "held": report.held_by_king,
        "capacity": report.capacity,
        "stewards": report.stewards,
        "vassals": report.vassals,
        "income": report.income,
        "towns": towns,
        "vassal": castle.map(vassal),
    })
    .to_string()
}

#[cfg(test)]
#[path = "province_tests.rs"]
mod tests;
