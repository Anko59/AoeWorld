//! What a seated Governor's province view shows (Overview seats, Details table). The server names
//! the province's towns and Castle; each Steward's own report and the Vassal's report are read
//! from the owner's buildings, so the numbers move with every building update. The view goes to
//! the page as one JSON string, written by hand: a JSON crate would grow the bundle for nine fields.
use aoe_protocol::{
    BuildingKind, ConstructionState, GameplayBuildingState, GovernorReport, StewardWait, UnitKind,
};
use std::fmt::Display;

fn wait(wait: StewardWait) -> &'static str {
    match wait {
        StewardWait::Growing => "training villagers",
        StewardWait::Census => "counting units",
        StewardWait::Full => "villager limit reached",
        StewardWait::NoTownCenter => "no Town Center",
        StewardWait::Food => "short of food",
        StewardWait::Population => "needs housing",
        StewardWait::Paused => "training is paused",
    }
}

/// A JSON number, or `null` when there is none.
fn number<T: Display>(value: Option<T>) -> String {
    value.map_or_else(|| "null".into(), |v| v.to_string())
}

fn quote(text: &str) -> String {
    let escaped: String = text
        .chars()
        .flat_map(|c| match c {
            '"' | '\\' => vec!['\\', c],
            c if c.is_control() => vec![' '],
            c => vec![c],
        })
        .collect();
    format!("\"{escaped}\"")
}

fn town(b: &GameplayBuildingState) -> String {
    let steward = b
        .garrison
        .iter()
        .find(|g| g.kind == UnitKind::Steward && g.hp > 0);
    let report = steward.and_then(|g| g.steward);
    let weights = report.map_or_else(
        || "null".into(),
        |r| format!("{:?}", r.weights.map(u32::from)),
    );
    let wait = report.map_or_else(|| "null".into(), |r| quote(wait(r.wait)));
    format!(
        "{{\"id\":{},\"x\":{},\"y\":{},\"complete\":{},\"queueFree\":{},\"training\":{},\"seated\":{},\"managed\":{},\"residents\":{},\"cap\":{},\"weights\":{weights},\"wait\":{wait}}}",
        b.id.0,
        b.footprint.min.x,
        b.footprint.min.y,
        b.construction == ConstructionState::Complete,
        b.production_queue.is_empty(),
        b.queued_units().any(|kind| kind == UnitKind::Steward),
        steward.is_some(),
        number(report.map(|r| r.managed)),
        number(report.map(|r| r.residents)),
        number(report.map(|r| r.cap)),
    )
}

fn vassal(b: &GameplayBuildingState) -> String {
    let seated = b
        .garrison
        .iter()
        .find(|g| g.kind == UnitKind::Vassal && g.hp > 0);
    let report = seated.and_then(|g| g.vassal);
    let next = report
        .and_then(|r| r.next)
        .map_or_else(|| "null".into(), |kind| quote(&format!("{kind:?}")));
    format!(
        "{{\"castle\":{},\"seated\":{},\"training\":{},\"queueFree\":{},\"crew\":{},\"completed\":{},\"total\":{},\"next\":{next}}}",
        b.id.0,
        seated.is_some(),
        b.queued_units().any(|kind| kind == UnitKind::Vassal),
        b.production_queue.is_empty(),
        number(report.map(|r| r.military)),
        number(report.map(|r| r.completed)),
        number(report.map(|r| r.total)),
    )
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
        .filter(|b| b.kind == BuildingKind::Castle)
        .map_or_else(|| "null".into(), vassal);
    let waits: Vec<_> = aoe_core::governor_waits(&report.stops)
        .map(|line| quote(&line))
        .collect();
    format!(
        "{{\"province\":{},\"order\":{},\"held\":{},\"capacity\":{},\"stewards\":{},\"vassals\":{},\"income\":{:?},\"waits\":[{}],\"towns\":[{}],\"vassal\":{castle}}}",
        report.province,
        quote(order),
        report.held_by_king,
        report.capacity,
        report.stewards,
        report.vassals,
        report.income,
        waits.join(","),
        towns.join(","),
    )
}

#[cfg(test)]
#[path = "province_tests.rs"]
mod tests;
