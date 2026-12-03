use super::{Client, owner};
use aoe_protocol::UnitKind;

/// Villagers and fishing ships work resources, and so do the villagers a
/// selected own building rallies to a resource.
pub(super) fn selected(client: &Client) -> bool {
    let player = owner(client);
    let rallying = client.selected.units.is_empty()
        && client
            .village
            .buildings
            .iter()
            .any(|b| Some(b.id) == client.selected.building_id && b.player == player);
    rallying
        || client.selected.units.iter().any(|id| {
            client.units.get(id).is_some_and(|u| {
                u.player == player && matches!(u.kind, UnitKind::Villager | UnitKind::FishingShip)
            })
        })
}
