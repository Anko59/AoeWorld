use super::*;
use aoe_core::{ArmyState, GeneralOrder, GeneralStatus, WorldPosition};

/// The shared army panel recognises a General by the leading -1. The ten
/// bounded rows are followed by the met opponents available for Defeat.
pub(super) fn values(id: EntityId, status: GeneralStatus, enemies: &[PlayerId]) -> Vec<f64> {
    let (order, x, y) = match status.order {
        Some(GeneralOrder::Defeat(player)) => (2., f64::from(player.0), 0.),
        Some(order) => {
            let at = order.destination().unwrap_or_default().tile_floor();
            let code = if matches!(order, GeneralOrder::Form { .. }) {
                3.
            } else {
                1.
            };
            (code, f64::from(at.x), f64::from(at.y))
        }
        None => (0., 0., 0.),
    };
    let mut rows = vec![
        -1.,
        f64::from(id.0),
        f64::from(status.wanted),
        f64::from(status.queued + status.released),
        order,
        x,
        y,
        status.armies.iter().flatten().count() as f64,
    ];
    for a in status.armies.into_iter().flatten() {
        let state = match a.state {
            ArmyState::Idle => 0.,
            ArmyState::Marching => 1.,
            ArmyState::Fighting => 2.,
            ArmyState::Joining => 3.,
            ArmyState::PlayerOrder => 4.,
        };
        rows.extend([
            f64::from(a.captain.0),
            f64::from(a.soldiers),
            state,
            f64::from(u8::from(a.engineer)),
        ]);
    }
    rows.extend(enemies.iter().map(|p| f64::from(p.0)));
    rows
}

pub(super) fn order(client: &mut Client, code: u32, target: u32, place: Option<WorldPosition>) {
    let [id] = client.selected.units.as_slice() else {
        return;
    };
    if client.units.get(id).is_none_or(|u| {
        u.player != super::super::mine(client) || u.hp == 0 || u.general().is_none()
    }) {
        return;
    }
    let order = match (code, place) {
        (20, Some(at)) => GeneralOrder::Move(at),
        (21, _) if target <= u32::from(u16::MAX) => GeneralOrder::Defeat(PlayerId(target as u16)),
        (30..=40, Some(gather)) => GeneralOrder::Form {
            captains: (code - 30) as u8,
            gather,
        },
        _ => return,
    };
    let message = aoe_protocol::GameplayClientMessage::GeneralOrder {
        sequence: client.next_sequence,
        entity_id: *id,
        order,
    };
    super::super::orders::send(client, message);
}

#[cfg(test)]
mod tests;
