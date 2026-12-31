//! Local groups retain positions when their units leave the camera subscription.
use super::{Client, navigation};
use aoe_core::EntityId;

#[inline(never)]
fn positions(client: &Client) -> Vec<f64> {
    let owner = crate::playground::game::village::mine(client);
    let mut values = Vec::new();
    for u in client.units.values() {
        // Like the dead, a deserter drops out of his control group.
        let p = if u.player == owner && u.hp > 0 && u.task != aoe_protocol::UnitTask::Deserting {
            u.position.as_tiles()
        } else {
            [f64::NAN; 2]
        };
        values.extend_from_slice(&[f64::from(u.id.0), p[0], p[1]]);
    }
    values
}

/// The player's living units of the last picture, when this connection is a new
/// one to the seat the page already plays. The control groups then stay.
pub(in super::super) fn held(client: &Client, seat: (u64, EntityId)) -> Option<Vec<EntityId>> {
    if client.village.sightings_owner != Some(seat) {
        return None;
    }
    let owner = crate::playground::game::village::mine(client);
    let units = client.units.values();
    Some(
        units
            .filter(|u| u.player == owner && u.hp > 0)
            .map(|u| u.id)
            .collect(),
    )
}

/// Takes out of the groups who died while the connection was away. The first
/// picture holds every unit the player has on the map, wherever the camera is,
/// so one that is missing and stands in no building is dead.
pub(in super::super) fn returned(client: &mut Client) {
    let Some(held) = client.village.groups_held.take() else {
        return;
    };
    let buildings = &client.village.buildings;
    let inside = |id| {
        buildings
            .iter()
            .any(|b| b.garrison.iter().any(|g| g.id == id))
    };
    let dead: Vec<_> = held
        .into_iter()
        .filter(|id| !client.units.contains_key(id) && !inside(*id))
        .flat_map(|id| [f64::from(id.0), f64::NAN, f64::NAN])
        .collect();
    navigation::groups_update(&dead);
}

pub(in super::super) fn update(client: &Client) {
    if navigation::group_members() != 0 {
        navigation::groups_update(&positions(client));
    }
}

#[inline(never)]
pub(in crate::playground) fn key(client: &mut Client, action: u32) {
    let serving = |id: &&EntityId| {
        let unit = client.units.get(id);
        unit.is_none_or(|u| u.task != aoe_protocol::UnitTask::Deserting)
    };
    let selected: Vec<_> = client
        .selected
        .units
        .iter()
        .filter(serving)
        .map(|id| id.0)
        .collect();
    let result = navigation::control_group(action, &selected, &positions(client)).to_vec();
    if result.is_empty() {
        return;
    }
    crate::playground::game::village::construction::cancel(client);
    client.village.clear_move_cursor();
    client.village.unload_cursor = false;
    client
        .selected
        .units(result.into_iter().map(EntityId).collect());
}
