//! A manager's order that names a place waits for the player to click it on the map (#2012):
//! the command grid arms it, the next left click sends it, a right click or Esc drops it.
use super::*;
use crate::playground::game::map;
use aoe_core::{TileCoord, TileRect, WorldPosition};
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
    let holder = (client.selected.units.clone(), client.selected.building_id);
    client.village.role_order = Some((code, holder));
    let _ = client.canvas.set_attribute("data-order-mode", "role");
}

/// Sends the armed order to the clicked place; true when one was armed, so the click is spent.
pub(in super::super::super) fn confirm(client: &mut Client, world: [f64; 2]) -> bool {
    let Some((code, (units, building))) = client.village.role_order.clone() else {
        return false;
    };
    // The order belongs to the manager it was armed for: with another selection the click is
    // an ordinary one.
    if units != client.selected.units || building != client.selected.building_id {
        super::super::orders::cancel_move_mode(client);
        return false;
    }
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
        .and_then(|b| {
            // Ground seen to be open first. A distant Castle's terrain is often not loaded,
            // and unknown ground is still worth marching to: the server decides.
            beside(b.footprint, |tile| open(client, tile, false))
                .or_else(|| beside(b.footprint, |tile| open(client, tile, true)))
        })
        .and_then(|tile| WorldPosition::from_tile_center(tile).ok())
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

/// Ground a unit can stand on, as far as this client knows; `unknown` answers for terrain
/// that is not loaded.
fn open(client: &Client, tile: TileCoord, unknown: bool) -> bool {
    !client
        .village
        .buildings
        .iter()
        .any(|b| b.contains_tile(tile))
        && map::terrain_tile(client, tile.x, tile.y)
            .map_or(unknown || client.map_content_hash.is_none(), |t| t.passable)
        && map::feedback::blocker_at(client, tile).is_none()
}

/// The first open tile around a building, nearest ring first, starting below it. A building's
/// own tiles refuse a march.
fn beside(footprint: TileRect, open: impl Fn(TileCoord) -> bool) -> Option<TileCoord> {
    let TileRect { min, max } = footprint;
    (1..=4).find_map(|ring| {
        let (left, right) = (min.x - ring, max.x - 1 + ring);
        let (top, bottom) = (min.y - ring, max.y - 1 + ring);
        let south = (left..=right).map(|x| TileCoord::new(x, bottom));
        let east = (top..bottom).map(|y| TileCoord::new(right, y));
        let west = (top..bottom).map(|y| TileCoord::new(left, y));
        let north = (left + 1..right).map(|x| TileCoord::new(x, top));
        south
            .chain(east)
            .chain(west)
            .chain(north)
            .find(|&tile| open(tile))
    })
}

#[cfg(test)]
#[path = "targeting_tests.rs"]
mod tests;
