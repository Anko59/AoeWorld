//! Shelter controls send ordinary owned-unit orders; occupants arrive on the wire.
use super::{Client, construction, orders::send, owner};
use aoe_core::ScreenPoint;
use aoe_protocol::{
    BuildingKind, ConstructionState, GameplayBuildingState, GameplayClientMessage as Message,
};
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(
    inline_js = "export function garrison_update(v, seconds) { window.aoeGarrison?.update(v, seconds); }"
)]
extern "C" {
    fn garrison_update(v: &[f64], seconds: i32);
}

fn capacity(kind: BuildingKind) -> u8 {
    crate::building_ui::rules(kind).garrison
}

pub(super) fn shelter_accepts(kind: BuildingKind, unit: aoe_protocol::UnitKind) -> bool {
    capacity(kind) != 0 && kind.admits_class(unit, crate::building_ui::content::unit_class(unit))
}

fn admits(client: &Client, kind: BuildingKind, unit: &aoe_protocol::GameplayUnitState) -> bool {
    if kind == BuildingKind::Monastery {
        super::relics::carries(client, unit.id)
    } else {
        shelter_accepts(kind, unit.kind)
    }
}

pub(super) fn target(client: &Client, point: ScreenPoint) -> Option<&GameplayBuildingState> {
    if client.village.move_cursor {
        return None;
    }
    let b = construction::target(client, point)?;
    (b.player == owner(client)
        && b.construction == ConstructionState::Complete
        && (b.hp == b.max_hp
            || client.village.garrison_cursor
            || super::selection::owned_units(client)
                .any(|unit| unit.kind == aoe_protocol::UnitKind::King)
            || b.kind == BuildingKind::Monastery)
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
                admits(client, BuildingKind::Castle, unit)
                    || admits(client, BuildingKind::TownCenter, unit)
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
    garrison_update(&values, remaining);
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
        _ => return,
    };
    send(client, message);
}
