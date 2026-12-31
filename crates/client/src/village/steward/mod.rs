//! Owner-visible domain presentation; economic decisions stay on the server.
use super::{Client, hud::worker_resource, owner};
use aoe_core::{EntityId, PlayerId};
use aoe_protocol::{BuildingKind, ConstructionState, GameplayUnitState, UnitKind};
use wasm_bindgen::prelude::wasm_bindgen;

mod mix;
mod territory;
pub(crate) use territory::Zones;
pub(in super::super) use territory::receive as receive_zone;
mod abbot;
mod general;
mod governor;
mod heroes;
mod province;
pub(in super::super) mod targeting;
mod vassal;

#[wasm_bindgen(
    inline_js = "export function steward_update(v, label, settings) { window.aoeSteward?.update(v, label, settings); } export function steward_settings() { return window.aoeSteward.settings(); }"
)]
extern "C" {
    fn steward_update(v: &[f64], label: &str, settings: &[u32]);
    fn steward_settings() -> Vec<u8>;
}

#[wasm_bindgen(inline_js = "export function captain_update(v) { window.aoeCaptain?.update(v); }")]
extern "C" {
    fn captain_update(v: &[f64]);
}

/// `[id, soldiers, state, training, queued, mix * 5, counts * 5, companies,
/// (leader, kind, size, state) * companies, crossing]`; the panel in
/// `web/interface/captain-panel.js` reads exactly this layout.
pub(super) fn panel_values(id: EntityId, g: aoe_protocol::CaptainStatus) -> Vec<f64> {
    let state = match g.state {
        aoe_protocol::CaptainState::Idle => 0.0,
        aoe_protocol::CaptainState::Marching => 1.0,
        aoe_protocol::CaptainState::Fighting => 2.0,
    };
    let mut values = vec![
        f64::from(id.0),
        f64::from(g.soldiers()),
        state,
        f64::from(u8::from(g.training)),
        f64::from(g.queued),
    ];
    values.extend(g.mix.iter().map(|&n| f64::from(n)));
    values.extend(g.counts.iter().map(|&n| f64::from(n)));
    values.push(g.companies.iter().flatten().count() as f64);
    for company in g.companies.into_iter().flatten() {
        values.extend([
            f64::from(company.leader.0),
            company.kind as u8 as f64,
            f64::from(company.size),
            company.state as u8 as f64,
        ]);
    }
    // Zero: no water stops him.
    values.push(g.crossing.map_or(0.0, |c| f64::from(c as u8 + 1)));
    values
}

#[wasm_bindgen(
    inline_js = "export function commander_update(v) { window.aoeCommander?.update(v); }"
)]
extern "C" {
    fn commander_update(v: &[f64]);
}

/// `[captain, soldiers, state]` when the whole selection is soldiers of one of the player's
/// Captains, else empty; `web/interface/hierarchy/commander.js` reads this layout.
pub(super) fn commander_values(
    units: &std::collections::BTreeMap<EntityId, GameplayUnitState>,
    selected: &[EntityId],
    player: PlayerId,
) -> Vec<f64> {
    let mut commanders = selected.iter().map(|id| {
        units
            .get(id)
            .filter(|u| u.player == player && u.hp > 0)
            .and_then(|u| u.commanded_by)
    });
    let Some(Some(captain)) = commanders.next() else {
        return Vec::new();
    };
    if commanders.any(|other| other != Some(captain)) {
        return Vec::new();
    }
    units
        .get(&captain)
        .and_then(|u| u.captain())
        .map_or_else(Vec::new, |g| {
            panel_values(captain, g).into_iter().take(3).collect()
        })
}

/// The panel's callback (action 9: Train on/off; action 10: slider, code =
/// role * 128 + percent) as a protocol command, given the current mix.
pub(super) fn panel_command(
    action: u32,
    code: u32,
    mix: [u8; 5],
) -> Option<aoe_protocol::CaptainCommand> {
    if action == 9 {
        return Some(aoe_protocol::CaptainCommand::SetTraining { enabled: code != 0 });
    }
    if action != 10 {
        return None;
    }
    let (role, share) = ((code / 128) as usize, (code % 128).min(100) as u8);
    let mix = mix::percentage(mix, role, share)?;
    Some(aoe_protocol::CaptainCommand::SetMix { mix })
}

/// Values for the lone selected owned Captain, or empty (the panel hides).
fn captain_panel(client: &Client, player: PlayerId) -> Vec<f64> {
    let mut selected = client.selected.units.iter();
    let (Some(id), None) = (selected.next(), selected.next()) else {
        return Vec::new();
    };
    client
        .units
        .get(id)
        .filter(|u| u.player == player && u.hp > 0)
        .map_or_else(Vec::new, |u| match u.command {
            aoe_protocol::CommandStatus::General(g) => {
                general::values(*id, g, &client.village.diplomacy.opponents)
            }
            aoe_protocol::CommandStatus::Captain(g) => panel_values(*id, g),
            aoe_protocol::CommandStatus::None => Vec::new(),
        })
}

/// The selected Captain's Train button or a mix slider.
pub(in super::super) fn captain_command(client: &mut Client, action: u32, code: u32) {
    let Some(&id) = client.selected.units.first() else {
        return;
    };
    let Some(g) = client
        .units
        .get(&id)
        .filter(|u| u.player == owner(client) && u.hp > 0)
        .and_then(|u| u.captain())
    else {
        return;
    };
    let Some(command) = panel_command(action, code, g.mix) else {
        return;
    };
    if let aoe_protocol::CaptainCommand::SetMix { mix } = command
        && let Some(captain) = client.units.get_mut(&id).and_then(|u| u.captain_mut())
    {
        // The sliders are the player's: show the change before the server echoes it.
        captain.mix = mix;
    }
    let sequence = client.next_sequence;
    let message = aoe_protocol::GameplayClientMessage::CaptainOrder {
        sequence,
        entity_id: id,
        command,
    };
    super::orders::send(client, message);
}

/// One line saying how many villagers the Steward manages and, when it is not
/// growing, why. Counts come from the server, not from the units in view.
fn describe(report: Option<aoe_protocol::StewardReport>) -> String {
    use aoe_protocol::StewardWait::*;
    let Some(r) = report else {
        return "Steward domain active · evaluating".into();
    };
    let limit = r.cap;
    let why = match r.wait {
        Growing => "training villagers",
        Full => "waiting: villager limit reached",
        Census => "waiting: too many units nearby to count",
        NoTownCenter => "waiting: no Town Center in its territory",
        Food => "waiting: not enough food",
        Population => "waiting: more housing needed",
        Paused if r.training => "waiting: villagers without work or a place come first",
        Paused => "waiting: villager training is off",
    };
    format!(
        "Steward domain active · {}/{limit} villagers managed · {} in territory · {why}",
        r.managed, r.residents
    )
}

pub(super) fn present(client: &Client, scale: f64) {
    commander_update(&if client.selected.buildings.is_empty() {
        commander_values(&client.units, &client.selected.units, owner(client))
    } else {
        Vec::new()
    });
    if client.selected.units.len() + client.selected.buildings.len() > 1 {
        vassal::hide();
        governor::hide();
        abbot::hide();
        heroes::hide();
        steward_card(&[]);
        steward_update(&[], "", &[]);
        captain_update(&[]);
        return;
    }
    vassal::present(client);
    governor::present(client);
    abbot::present(client);
    heroes::present(client);
    present_crews(client);
    // A watcher draws no domain: not one seat's alone.
    let player = super::mine(client);
    let mut label = String::new();
    let mut settings = Vec::new();
    let building = super::production::selected(client)
        .filter(|b| b.player == player && b.construction == ConstructionState::Complete);
    let points = building
        .filter(|b| matches!(b.kind, BuildingKind::TownCenter | BuildingKind::Castle))
        .map_or_else(Vec::new, |b| {
            territory::present(client, b.id, b.kind, scale)
        });
    if let Some(b) = building.filter(|b| b.kind == BuildingKind::TownCenter) {
        let steward = b
            .garrison
            .iter()
            .find(|g| g.kind == UnitKind::Steward && g.hp > 0);
        label = if let Some(v) = steward {
            if let Some(r) = v.steward {
                settings.push(v.id.0);
                settings.extend(r.weights.map(u32::from));
                settings.extend([u32::from(r.cap), u32::from(r.training)]);
            }
            describe(v.steward)
        } else {
            "Garrison a Steward here to activate its 100-tile domain".into()
        };
    } else if let Some(u) = client
        .selected
        .units
        .iter()
        .find_map(|id| client.units.get(id).filter(|u| u.player == player))
    {
        if let Some(g) = u.captain() {
            let state = match g.state {
                aoe_protocol::CaptainState::Idle => "idle",
                aoe_protocol::CaptainState::Marching => "marching",
                aoe_protocol::CaptainState::Fighting => "fighting",
            };
            label = format!("Captain · {} soldiers · {state}", g.soldiers());
        } else if u.commanded_by.is_some() {
            label = "Commanded by Captain".into();
        } else if u.managed_by.is_some() {
            label = "Managed by Steward".into();
        } else if u.kind == UnitKind::Vassal {
            label = "Garrison this Vassal in a Castle to fortify and defend its territory".into();
        } else if u.kind == UnitKind::Governor {
            label = "Garrison this Governor in a Town Center or Castle of a province to govern it"
                .into();
        } else if u.kind == UnitKind::Steward {
            label =
                "Garrison in any owned Town Center without a Steward to manage its economy".into();
        }
    }
    steward_update(&points, &label, &settings);
    captain_update(&captain_panel(client, player));
}

/// The role orders of the command grid; `place` is the clicked ground of an order that asks
/// for one (see `targeting`), which without it does nothing.
pub(super) fn menu_order(
    client: &mut Client,
    code: u32,
    target: u32,
    place: Option<aoe_core::WorldPosition>,
) {
    if targeting::needs_place(code) && place.is_none() {
        return;
    }
    if matches!(code, 20 | 21 | 30..=40) {
        general::order(client, code, target, place);
        return;
    }
    if (7..=10).contains(&code) {
        abbot::order(client, code, place);
        return;
    }
    if (11..=13).contains(&code) {
        heroes::order(client, code, place);
        return;
    }
    if (3..=6).contains(&code) || code == 14 {
        governor::order(client, code, target, place);
        return;
    }
    if code == 2 {
        vassal::order(client);
        return;
    }
    let Some(steward_id) = super::production::selected(client)
        .filter(|b| b.player == owner(client) && b.kind == BuildingKind::TownCenter)
        .and_then(|b| {
            b.garrison
                .iter()
                .find(|g| g.kind == UnitKind::Steward && g.hp > 0)
        })
        .map(|g| g.id)
    else {
        return;
    };
    let sequence = client.next_sequence;
    let message = if code == 1 {
        aoe_protocol::GameplayClientMessage::StewardDismissOrder {
            sequence,
            steward_id,
        }
    } else {
        let values = steward_settings();
        let [food, wood, gold, stone, cap, training] = values.as_slice() else {
            return;
        };
        aoe_protocol::GameplayClientMessage::StewardSettingsOrder {
            sequence,
            steward_id,
            weights: [*food, *wood, *gold, *stone],
            cap: *cap,
            training: *training == 1,
        }
    };
    super::orders::send(client, message);
}

// The seated Steward's board (#2009): its crews by resource and the Governor above it.
#[wasm_bindgen(inline_js = "export function steward_card(v) { window.aoeSteward?.card(v); }")]
extern "C" {
    fn steward_card(v: &[f64]);
}

/// Living villagers of one Steward on food, wood, gold, stone and other work.
pub(crate) fn crew_count<'a>(
    units: impl Iterator<Item = &'a GameplayUnitState>,
    steward: EntityId,
) -> [u32; 5] {
    let mut crews = [0; 5];
    for u in
        units.filter(|u| u.hp > 0 && u.kind == UnitKind::Villager && u.managed_by == Some(steward))
    {
        crews[worker_resource(u).map_or(4, |kind| kind as usize)] += 1;
    }
    crews
}

/// `[town, governor's building (-1 none), food, wood, gold, stone, other]` of the
/// selected Town Center with a seated Steward, else nothing.
fn crew_values(client: &Client) -> Vec<f64> {
    let Some(town) = super::production::selected(client)
        .filter(|b| b.player == owner(client) && b.kind == BuildingKind::TownCenter)
    else {
        return Vec::new();
    };
    let Some(steward) = town
        .garrison
        .iter()
        .find(|g| g.kind == UnitKind::Steward && g.hp > 0)
    else {
        return Vec::new();
    };
    let governor = client.village.buildings.iter().find(|b| {
        b.player == town.player
            && b.garrison
                .iter()
                .any(|g| g.hp > 0 && g.governor.is_some_and(|r| r.towns.contains(&Some(town.id))))
    });
    let mut values = vec![
        f64::from(town.id.0),
        governor.map_or(-1.0, |b| f64::from(b.id.0)),
    ];
    values.extend(crew_count(client.units.values(), steward.id).map(f64::from));
    values
}

fn present_crews(client: &Client) {
    steward_card(&crew_values(client));
}
