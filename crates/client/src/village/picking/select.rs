use super::{Client, actor, building_target, owner, resource_target};
use aoe_core::{EntityId, ScreenPoint};

pub(super) fn click(client: &mut Client, point: ScreenPoint, unit: Option<EntityId>, add: bool) {
    let player = owner(client);
    if let Some((id, true, _)) = actor(client, point) {
        // A ground carcass must not hide a living unit standing on it.
        let living = client
            .village
            .animals
            .iter()
            .any(|a| a.id == id && a.hp > 0);
        if living || unit.is_none() {
            client.selected.units(vec![id]);
            return;
        }
    }
    if let Some(id) = unit {
        if add
            && client
                .units
                .get(&id)
                .is_some_and(|unit| unit.player == player)
        {
            keep_owned(client, player);
            client.selected.toggle_unit(id);
        } else {
            client.selected.units(vec![id]);
        }
        return;
    }
    if let Some((_, id, _)) = resource_target(client, point) {
        client.selected.resource(id);
    } else if let Some((_, id)) = building_target(client, point) {
        if add
            && client
                .village
                .buildings
                .iter()
                .any(|b| b.id == id && b.player == player)
        {
            keep_owned(client, player);
            client.selected.toggle_building(id);
        } else {
            client.selected.building(id);
        }
    } else {
        client.selected = Default::default();
    }
}

fn keep_owned(client: &mut Client, player: aoe_core::PlayerId) {
    client.selected.units.retain(|id| {
        client
            .units
            .get(id)
            .is_some_and(|unit| unit.player == player)
    });
    client.selected.buildings.retain(|id| {
        client
            .village
            .buildings
            .iter()
            .any(|b| b.id == *id && b.player == player)
    });
    if client
        .selected
        .building_id
        .is_some_and(|id| !client.selected.buildings.contains(&id))
    {
        client.selected.building_id = client.selected.buildings.first().copied();
    }
}
