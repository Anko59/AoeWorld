//! Clicks on an own finished building: shelter after the Garrison button, else loads are unloaded.
//! Shelter controls send ordinary owned-unit orders; occupants arrive on the wire.
use super::{
    Client, construction,
    orders::{send, send_lists},
    owner,
};
use aoe_core::{EntityId, ScreenPoint};
use aoe_protocol::{
    BuildingKind, ConstructionState, GameplayBuildingState, GameplayClientMessage as Message,
    GameplayUnitState, UnitKind,
};
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(
    inline_js = "export function garrison_update(v, seconds, siege) { window.aoeGarrison?.update(v, seconds, siege); }"
)]
extern "C" {
    fn garrison_update(v: &[f64], seconds: i32, siege: &[u8]);
}

fn capacity(kind: BuildingKind) -> u8 {
    crate::building_ui::rules(kind).garrison
}

pub(super) fn shelter_accepts(kind: BuildingKind, unit: aoe_protocol::UnitKind) -> bool {
    capacity(kind) != 0 && kind.admits_class(unit, crate::building_ui::content::unit_class(unit))
}

fn admits(client: &Client, kind: BuildingKind, unit: &GameplayUnitState) -> bool {
    if kind == BuildingKind::Monastery {
        super::relics::carries(client, unit.id)
    } else {
        // A plain click seats the King. Workers unload unless Garrison is active.
        (client.village.garrison_cursor || unit.kind == UnitKind::King)
            && shelter_accepts(kind, unit.kind)
    }
}

pub(super) fn target(client: &Client, point: ScreenPoint) -> Option<&GameplayBuildingState> {
    if client.village.move_cursor {
        return None;
    }
    let b = construction::target(client, point)?;
    (b.player == owner(client)
        && b.construction == ConstructionState::Complete
        && super::selection::owned_units(client).any(|unit| admits(client, b.kind, unit)))
    .then_some(b)
}

pub(super) fn hover(client: &Client, building: &GameplayBuildingState) -> f64 {
    if building.kind == BuildingKind::Monastery {
        if super::relics::stored(client, building.id).is_some_and(|store| store.full) {
            3.0
        } else {
            14.0
        }
    } else if building.garrison.len() < usize::from(capacity(building.kind)) {
        11.0
    } else {
        3.0
    }
}

pub(in super::super) fn interact(client: &mut Client, point: ScreenPoint) -> bool {
    let Some(b) = target(client, point) else {
        return false;
    };
    let (building_id, kind) = (b.id, b.kind);
    let ids: Vec<_> = super::selection::owned_units(client)
        .filter(|unit| admits(client, kind, unit))
        .map(|unit| unit.id)
        .collect();
    for entity_ids in ids.chunks(aoe_core::MAX_FORMATION_MEMBERS) {
        let sequence = client.next_sequence;
        let message = if let [entity_id] = entity_ids {
            Message::GarrisonOrder {
                sequence,
                entity_id: *entity_id,
                building_id,
            }
        } else {
            Message::GarrisonSelectionOrder {
                sequence,
                entity_ids: entity_ids.to_vec(),
                building_id,
            }
        };
        send(client, message);
    }
    client.village.garrison_cursor = false;
    let _ = client.canvas.set_attribute("data-order-mode", "");
    true
}

/// The loads a building kind takes, Food/Wood/Gold/Stone order.
fn accepts(kind: BuildingKind) -> [bool; 4] {
    crate::building_ui::rules(kind).accepts
}

/// Whether `unit` can unload what it carries at a building of `kind` that takes `accepts`.
pub(super) fn unloads(kind: BuildingKind, accepts: [bool; 4], unit: &GameplayUnitState) -> bool {
    let load = unit.carried.filter(|load| load.amount > 0);
    load.is_some_and(|load| accepts[load.kind as usize])
        && (unit.kind == UnitKind::Villager
            || (unit.kind == UnitKind::FishingShip && kind == BuildingKind::Dock))
}

fn drop_off(client: &Client, point: ScreenPoint) -> Option<(&GameplayBuildingState, [bool; 4])> {
    if client.village.move_cursor || client.village.garrison_cursor {
        return None;
    }
    let b = construction::target(client, point)
        .filter(|b| b.construction == ConstructionState::Complete)?;
    let accepts = accepts(b.kind);
    accepts.contains(&true).then_some((b, accepts))
}

/// What a click on a drop-off does: the load it would take, or none where the workers only walk
/// there. No answer where a click repairs or does nothing of this.
pub(super) fn unload_hover(
    client: &Client,
    point: ScreenPoint,
) -> Option<Option<aoe_protocol::ResourceKind>> {
    let (b, accepts) = drop_off(client, point)?;
    let load = super::selection::owned_units(client)
        .find(|unit| unloads(b.kind, accepts, unit))
        .and_then(|unit| unit.carried);
    if let Some(load) = load {
        return Some(Some(load.kind));
    }
    (b.hp == b.max_hp && !construction::builders(client).is_empty()).then_some(None)
}

/// Every selected villager goes to the drop-off by its own load: one it takes is unloaded there,
/// the others walk beside the building, or repair it when it is damaged.
fn unload(client: &mut Client, point: ScreenPoint) -> bool {
    let Some((b, accepts)) = drop_off(client, point) else {
        return false;
    };
    let (building_id, whole) = (b.id, b.hp == b.max_hp);
    let mut ids: Vec<EntityId> = super::selection::owned_units(client)
        .filter(|unit| unloads(b.kind, accepts, unit))
        .map(|unit| unit.id)
        .collect();
    let mut others = construction::builders(client);
    others.retain(|id| !ids.contains(id));
    if whole {
        ids.append(&mut others);
    }
    if ids.is_empty() {
        return false;
    }
    send_lists(client, ids, |sequence, entity_ids| {
        Message::DropOffSelectionOrder {
            sequence,
            entity_ids,
            building_id,
        }
    });
    if !others.is_empty() {
        construction::work_on(client, others, building_id);
    }
    true
}

/// A right click on an own building: into it after the Garrison button, else to unload.
pub(super) fn click(client: &mut Client, point: ScreenPoint) -> bool {
    // Check workers before interact clears the Garrison cursor. A plain click
    // can both unload workers and seat a King from the same selection.
    let unloaded = unload(client, point);
    interact(client, point) || unloaded
}

pub(super) fn shelter_controls(building: Option<&GameplayBuildingState>) -> (bool, bool) {
    let Some(building) = building else {
        return (false, false);
    };
    let bell = building.kind == BuildingKind::TownCenter
        && building.construction == ConstructionState::Complete;
    let back_to_work = building
        .garrison
        .iter()
        .any(|unit| unit.kind == aoe_protocol::UnitKind::Villager);
    (bell, back_to_work)
}

pub(super) fn present(client: &Client) {
    let b = client.village.buildings.iter().find(|b| {
        client.selected.units.is_empty()
            && Some(b.id) == client.selected.building_id
            && b.player == owner(client)
    });
    let (bell, back_to_work) = shelter_controls(b);
    let mut values = vec![
        b.filter(|b| b.construction == ConstructionState::Complete)
            .map_or(0.0, |b| f64::from(capacity(b.kind))),
        f64::from(u8::from(super::selection::owned_units(client).any(
            |unit| {
                shelter_accepts(BuildingKind::Castle, unit.kind)
                    || shelter_accepts(BuildingKind::TownCenter, unit.kind)
            },
        ))),
        f64::from(u8::from(bell)),
        f64::from(u8::from(back_to_work)),
    ];
    if let Some(b) = b {
        for u in &b.garrison {
            values.extend([
                f64::from(u.id.0),
                f64::from(u.kind as u16),
                f64::from(u.hp),
                f64::from(u.max_hp),
            ]);
        }
    }
    let remaining = match client.village.diplomacy.crown {
        Some(aoe_core::CrownState::Away { exile_at, .. }) => exile_at
            .saturating_sub(client.village.tick)
            .div_ceil(u64::from(client.config.tick_hz.max(1)))
            as i32,
        _ => -1,
    };
    garrison_update(&values, remaining, &siege_card(client));
}

/// The selected seat for its card, for its owner and for everybody else:
/// whose (1 mine, 2 an enemy's, 3 an enemy's I raze, 4 a friend's), occupation in percent
/// and whether soldiers hold their fire. Empty where there is no seat.
fn siege_card(client: &Client) -> Vec<u8> {
    let seat = client.village.buildings.iter().find(|b| {
        client.selected.units.is_empty() && Some(b.id) == client.selected.building_id && is_seat(b)
    });
    seat.map_or_else(Vec::new, |b| {
        let whose = if b.player == owner(client) {
            1
        } else if !super::diplomacy::at_war(client, b.player) {
            4
        } else if b.flags.razing() {
            3
        } else {
            2
        };
        vec![
            whose,
            occupation_percent(b.flags),
            u8::from(b.flags.fire_held()),
        ]
    })
}

/// A finished Town Center or Castle, the buildings that can be taken.
pub(super) fn is_seat(b: &GameplayBuildingState) -> bool {
    matches!(b.kind, BuildingKind::TownCenter | BuildingKind::Castle)
        && b.construction == ConstructionState::Complete
}

pub(super) fn occupation_percent(flags: aoe_protocol::BuildingFlags) -> u8 {
    (u16::from(flags.occupation()) * 100 / 15) as u8
}

pub(super) fn menu_action(client: &mut Client, code: u32, target: aoe_core::EntityId) {
    if code == 0 {
        construction::cancel(client);
        client.village.clear_move_cursor();
        client.village.garrison_cursor = true;
        let _ = client.canvas.set_attribute("data-order-mode", "garrison");
        return;
    }
    let Some(building_id) = client.selected.building_id else {
        return;
    };
    let sequence = client.next_sequence;
    let message = match code {
        1 | 4 => Message::UngarrisonOrder {
            sequence,
            building_id,
            entity_id: (code == 4).then_some(target),
        },
        2 => Message::BackToWorkOrder {
            sequence,
            building_id,
        },
        3 => Message::TownBellOrder {
            sequence,
            building_id,
        },
        5 | 6 => Message::RazeOrder {
            sequence,
            building_id,
            raze: code == 5,
        },
        _ => return,
    };
    send(client, message);
}
