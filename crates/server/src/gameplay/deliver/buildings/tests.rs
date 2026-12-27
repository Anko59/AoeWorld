use super::*;
use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig};
use aoe_simulation::GameWorld;
use std::collections::BTreeMap;

#[tokio::test]
async fn full_delivery_removes_first_then_prefers_plans_and_emits_ids_in_order() {
    let service = crate::GameplayService::new(Seed(3));
    let (sender, _rx) = tokio::sync::mpsc::channel(16);
    let (id, _) = service.register(None, sender).await;
    let mut sessions = service.sessions.lock().await;
    let session = sessions.get_mut(&id).unwrap();
    let owner = session.viewer;
    let other = PlayerId(owner.0 ^ 1);
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let tc = world
        .place_town_center(owner, TileCoord::new(80, 80))
        .unwrap();
    let base = crate::gameplay::economy::wire_building_state(&world.building(tc).unwrap(), None);
    let state = |n| {
        let mut b = base.clone();
        b.id = EntityId(n);
        b.player = if matches!(n, 8 | 9) { other } else { owner };
        b.footprint = TileRect::from_xywh(if n == 8 { 140 } else { 80 }, 80, 3, 3);
        b
    };
    session.resident_buildings.clear();
    for n in [1, 4, 5, 6, 7, 8, 9, 10] {
        let mut old = state(n);
        if matches!(n, 4 | 7 | 9) {
            old.hp -= 1;
        }
        session.resident_buildings.insert(old.id, old);
    }
    let map = |ids: &[u32]| {
        ids.iter()
            .map(|&n| (EntityId(n), state(n)))
            .collect::<BTreeMap<_, _>>()
    };
    let full = Buildings::Full(map(&[2, 4, 5, 8, 9, 11]).into(), map(&[3, 6, 7, 12]));
    let region = TileRect::from_xywh(60, 60, 40, 40);
    for (all, unit_zoom, gone, wanted) in [
        (true, true, vec![1, 8, 10], vec![3, 7, 12, 2, 4, 9, 11]),
        // This far view need not send a change to an opponent's hp alone.
        (true, false, vec![1, 10], vec![3, 7, 12, 2, 4, 11]),
        (false, true, vec![1, 10], vec![3, 7, 12, 2, 4, 9, 11]),
    ] {
        let sub = Subscription {
            revision: 1,
            region,
            unit_zoom,
        };
        let sight = Sight { player: owner, all };
        for limit in 0..=13 {
            let result = diff(session, sub, &full, sight, limit);
            let removals = gone
                .iter()
                .take(limit)
                .copied()
                .map(EntityId)
                .collect::<Vec<_>>();
            let mut selected = wanted
                .iter()
                .take(limit - removals.len())
                .copied()
                .map(state)
                .collect::<Vec<_>>();
            selected.sort_unstable_by_key(|b| b.id);
            assert_eq!(result.removals, removals);
            assert_eq!(result.changed, selected);
            assert_eq!(result.more, gone.len() + wanted.len() > limit);
        }
    }
}
