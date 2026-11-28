use super::*;
use aoe_protocol::VassalJobs;

#[wasm_bindgen(
    inline_js = "export function vassal_update(v, label, jobs, squads, effects) { window.aoeVassal?.update(v, label, jobs, squads, effects); } export function vassal_selected() { return window.aoeVassal?.selected() ?? 0; } export function vassal_settings() { return window.aoeVassal?.settings() ?? new Uint8Array(); }"
)]
extern "C" {
    fn vassal_update(v: &[u32], label: &str, jobs: &str, squads: &str, effects: &str);
    fn vassal_selected() -> u32;
    fn vassal_settings() -> Vec<u8>;
}

fn occupants(client: &Client) -> impl Iterator<Item = &aoe_protocol::GarrisonUnitState> {
    super::super::production::selected(client)
        .filter(|b| b.player == owner(client) && b.kind == BuildingKind::Castle)
        .into_iter()
        .flat_map(|b| &b.garrison)
        .filter(|g| g.kind == UnitKind::Vassal && g.hp > 0 && g.vassal.is_some())
}

fn selected(client: &Client) -> Option<&aoe_protocol::GarrisonUnitState> {
    let mut occupants = occupants(client);
    let first = occupants.next()?;
    let requested = vassal_selected();
    if first.id.0 == requested {
        return Some(first);
    }
    occupants.find(|g| g.id.0 == requested).or(Some(first))
}

fn jobs_text(groups: [VassalJobs; 3]) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    for jobs in groups {
        for job in jobs.recent.into_iter().flatten() {
            let _ = write!(text, "{:?} at {}, {}\t", job.kind, job.tile.x, job.tile.y);
        }
        text.push('\n');
    }
    text
}

fn squads_text(squads: [[u8; 3]; 5]) -> String {
    use std::fmt::Write;
    let mut rows = String::new();
    let names = ["Infantry", "Archers", "Cavalry", "Siege", "Scouts"];
    for (name, [holding, moving, attacking]) in names.into_iter().zip(squads) {
        let jobs = [
            ("attacking", attacking),
            ("moving", moving),
            ("holding", holding),
        ]
        .into_iter()
        .filter(|&(_, count)| count != 0)
        .map(|(task, count)| format!("{count} {task}"))
        .collect::<Vec<_>>();
        if !jobs.is_empty() {
            let _ = writeln!(rows, "{name} · {}", jobs.join(", "));
        }
    }
    rows
}

pub(super) fn present(client: &Client) {
    let Some((g, r)) = selected(client).and_then(|g| g.vassal.map(|r| (g, r))) else {
        vassal_update(&[], "", "", "", "");
        return;
    };
    let why = [
        "working",
        "waiting for economy reserve",
        "waiting for available builders",
        "site blocked or unreachable",
        "development paused",
        "development complete",
        "waiting for age",
    ]
    .get(usize::from(r.wait))
    .copied()
    .unwrap_or("waiting");
    let alert = if r.alert {
        format!(" · UNDER ATTACK · {} General(s) responding", r.responding)
    } else {
        " · holding territory".to_owned()
    };
    let label = format!("{}/20 military{alert} · {why}", r.military);
    let mut values = vec![
        g.id.0,
        u32::from(r.alert),
        r.current.count,
        r.planned.count,
        r.finished.count,
    ];
    values.extend(r.settings.map(u32::from));
    values.extend(occupants(client).map(|g| g.id.0));
    vassal_update(
        &values,
        &label,
        &jobs_text([r.current, r.planned, r.finished]),
        &squads_text(r.squads),
        &effects_text(r.effects),
    );
}

pub(super) fn hide() {
    vassal_update(&[], "", "", "", "");
}

fn effects_text(effects: aoe_protocol::VassalEffects) -> String {
    let [
        [towers, towers_built],
        [walls, walls_built],
        [gates, gates_built],
    ] = effects.fortifications;
    let radius = effects.ring_radius;
    let road = if effects.surveying_roads {
        "Surveying road routes…".to_owned()
    } else {
        format!("{} road tiles left", effects.road_tiles_left)
    };
    format!(
        "{towers} towers planned, {towers_built} built · {walls_built}/{walls} wall tiles · {gates_built}/{gates} gates · {radius}-tile radius\n{road}\n{} builders · cap {} · {} new foundations",
        effects.builders, effects.builder_limit, effects.foundation_limit
    )
}

pub(super) fn order(client: &mut Client) {
    let Some(vassal_id) = selected(client).map(|g| g.id) else {
        return;
    };
    let Ok(settings) = vassal_settings().try_into() else {
        return;
    };
    let message = aoe_protocol::GameplayClientMessage::VassalSettingsOrder {
        sequence: client.next_sequence,
        vassal_id,
        settings,
    };
    super::super::orders::send(client, message);
}

#[cfg(test)]
#[path = "vassal_tests.rs"]
mod tests;
