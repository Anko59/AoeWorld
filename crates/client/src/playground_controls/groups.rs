//! Local groups retain positions when their units leave the camera subscription.
use super::{Client, navigation};
use aoe_core::EntityId;

#[inline(never)]
fn positions(client: &Client) -> Vec<f64> {
    let owner = crate::playground::game::village::owner(client);
    let mut values = Vec::new();
    for u in client.units.values() {
        let p = if u.player == owner && u.hp > 0 {
            u.position.as_tiles()
        } else {
            [f64::NAN; 2]
        };
        values.extend_from_slice(&[f64::from(u.id.0), p[0], p[1]]);
    }
    values
}

/// The tick of the last picture before a connection ended, and where the
/// player's living units stood in it.
type Held = (u64, Vec<(EntityId, [f64; 2])>);

/// Faster than any unit walks, in tiles a second.
const FASTEST_TILES_A_SECOND: f64 = 4.0;

/// A new connection to the seat this page already plays keeps its groups.
pub(in super::super) fn held(client: &Client, seat: (u64, EntityId)) -> Option<Held> {
    if client.village.sightings_owner != Some(seat) {
        return None;
    }
    let owner = crate::playground::game::village::owner(client);
    let units = client.units.values();
    Some((
        client.village.tick,
        units
            .filter(|u| u.player == owner && u.hp > 0)
            .map(|u| (u.id, u.position.as_tiles()))
            .collect(),
    ))
}

/// Takes out of the groups who died while the connection was away. The server
/// tells of the units in view only, so one that is missing died unless it had
/// the time to walk out of the view.
pub(in super::super) fn returned(client: &mut Client, tick: u64) {
    let (Some((left, units)), Some(view)) =
        (client.village.groups_held.take(), client.streamed_region)
    else {
        return;
    };
    let seconds = tick.saturating_sub(left) as f64 / f64::from(client.config.tick_hz.max(1));
    let edge = 1.0 + FASTEST_TILES_A_SECOND * seconds;
    let inside =
        |at: f64, min: i32, max: i32| at >= f64::from(min) + edge && at <= f64::from(max) - edge;
    let dead: Vec<_> = units
        .into_iter()
        .filter(|(id, [x, y])| {
            !client.units.contains_key(id)
                && inside(*x, view.min.x, view.max.x)
                && inside(*y, view.min.y, view.max.y)
        })
        .flat_map(|(id, _)| [f64::from(id.0), f64::NAN, f64::NAN])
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
    let selected: Vec<_> = client.selected.units.iter().map(|id| id.0).collect();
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
