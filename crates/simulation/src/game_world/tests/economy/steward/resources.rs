use super::*;
pub(super) fn wood_domain(workers: usize) -> (GameWorld, ResourceNode, EntityId, EntityId) {
    wood_domain_in(resource_world(ResourceKind::Wood), workers)
}

pub(super) fn wood_domain_in(
    (mut w, node, worker): (GameWorld, ResourceNode, EntityId),
    workers: usize,
) -> (GameWorld, ResourceNode, EntityId, EntityId) {
    let near = TileCoord::new(node.tile.x + 14, node.tile.y + 14);
    w.initialize_village(PlayerId(0), near).unwrap();
    let tc = w
        .player_buildings_of(PlayerId(0), BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    let anchor = w.building(tc).unwrap().footprint.min;
    let mut site = None;
    for radius in 6..=40 {
        for (dx, dy) in [(radius, 0), (0, radius), (-radius, 0), (0, -radius)] {
            let at = TileCoord::new(anchor.x + dx, anchor.y + dy);
            if w.validate_building_placement(PlayerId(0), BuildingKind::TownCenter, at)
                .is_ok()
            {
                site = Some(at);
                break;
            }
        }
        if site.is_some() {
            break;
        }
    }
    let at = site.expect("local clear Town Center site");
    let footprint = aoe_core::TileRect::from_xywh(at.x, at.y, 4, 4);
    let town_center = w
        .insert_building(PlayerId(0), BuildingKind::TownCenter, footprint, true)
        .unwrap();
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Castle;
    p.stockpile = Stockpile {
        food: 10_000,
        wood: 1_000,
        gold: 10_000,
        stone: 10_000,
    };
    // With no drop-off left, the manager must build one through normal orders.
    w.destroy_building(tc);
    let exit = (at.y - 1..=at.y + 4)
        .flat_map(|y| (at.x - 1..=at.x + 4).map(move |x| TileCoord::new(x, y)))
        .find(|t| w.tile_free(*t))
        .unwrap();
    let id = w
        .spawn_kind(
            PlayerId(0),
            UnitKind::Steward,
            WorldPosition::from_tile_center(exit).unwrap(),
        )
        .unwrap();

    w.issue_garrison(PlayerId(0), id, town_center).unwrap();
    for _ in 1..workers {
        w.spawn_villager(PlayerId(0), w.unit(worker).unwrap().position)
            .unwrap();
    }
    advance(&mut w, 2);
    (w, node, worker, id)
}

// The bundle combines automatic Steward jobs with eco2 reservations and perf3
// walking proposals. Managed orders must maintain the ordinary target index,
// including workers approaching a tree or returning with a load.
