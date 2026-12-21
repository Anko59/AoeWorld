//! A manager's order that names a place waits for the player to click it on the map (#2012):
//! the command grid arms it, the next left click sends it, a right click or Esc drops it.
use super::*;
use aoe_core::WorldPosition;
use aoe_protocol::GameplayClientMessage as Message;

/// Found town, train a Steward, attach to a General or a town, sweep and watch. The other
/// orders take effect where they are given.
pub(super) const fn needs_place(code: u32) -> bool {
    matches!(code, 4 | 5 | 7 | 8 | 11 | 12)
}

pub(in super::super) fn arm(client: &mut Client, code: u32) {
    if !needs_place(code) {
        return;
    }
    super::super::construction::cancel(client);
    super::super::orders::cancel_move_mode(client);
    client.village.garrison_cursor = false;
    client.village.unload_cursor = false;
    client.village.role_order = Some(code);
    let _ = client.canvas.set_attribute("data-order-mode", "role");
}

/// Sends the armed order to the clicked place; true when one was armed, so the click is spent.
pub(in super::super::super) fn confirm(client: &mut Client, world: [f64; 2]) -> bool {
    let Some(code) = client.village.role_order else {
        return false;
    };
    let size = [client.config.width_tiles, client.config.height_tiles];
    let inside = |(at, tiles): (f64, i32)| (0.0..f64::from(tiles)).contains(&at);
    if world.into_iter().zip(size).all(inside)
        && let Some(place) = super::super::orders::ground(client, world)
    {
        super::menu_order(client, code, 0, Some(place));
        super::super::orders::cancel_move_mode(client);
    }
    true
}

/// A General walks home: a plain march to the Castle that raised him.
pub(in super::super) fn retreat(client: &mut Client) {
    let player = owner(client);
    let mut ids = client.selected.units.iter();
    let (Some(&id), None) = (ids.next(), ids.next()) else {
        return;
    };
    let Some(home) = client
        .units
        .get(&id)
        .filter(|u| u.player == player && u.kind == UnitKind::General)
        .and_then(|u| u.home_castle)
    else {
        return;
    };
    let Some(destination) = client
        .village
        .buildings
        .iter()
        .find(|b| b.id == home && b.player == player)
        .and_then(|b| WorldPosition::from_tile_center(b.footprint.min).ok())
    else {
        return;
    };
    let message = Message::MoveOrder {
        sequence: client.next_sequence,
        entity_id: id,
        destination,
        attack_move: false,
    };
    super::super::orders::send(client, message);
}

#[cfg(test)]
#[path = "targeting_tests.rs"]
mod tests;
