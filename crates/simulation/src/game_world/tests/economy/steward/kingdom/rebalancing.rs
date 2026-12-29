use super::*;
// These crops have clear ordinary delivery routes. A watchdog-abandoned job
// is a different boundary from productive work interrupted by a stock change.
fn productive_farmers() -> (GameWorld, EntityId, Vec<EntityId>, ResourceNode) {
    let (mut w, _) = GameWorld::steward_stability_demo(aoe_core::Seed(7)).unwrap();
    // Use normal game speed for all deadlines in these regressions.
    w.config.tick_hz = 20;
    let steward = w.units().find(|u| u.kind == UnitKind::Steward).unwrap().id;
    let tc = w
        .buildings()
        .find(|b| b.kind == BuildingKind::TownCenter)
        .unwrap()
        .id;
    let workers: Vec<_> = w
        .units()
        .filter(|u| u.kind == UnitKind::Villager)
        .map(|u| u.id)
        .collect();
    let from = w.building(tc).unwrap().footprint.min;
    let node = w
        .nearest_resource(from, ResourceKind::Wood, 100, None)
        .unwrap();
    w.issue_garrison(PlayerId(0), steward, tc).unwrap();
    for _ in 0..800 {
        w.advance();
        if workers
            .iter()
            .all(|id| w.steward_controller(*id) == Some(steward))
        {
            break;
        }
    }
    assert_eq!(assigned(&w, steward, &workers, ResourceKind::Food), 20);
    (w, steward, workers, node)
}

#[test]
fn moderate_shortage_preserves_farmers_and_assigns_new_idle_workers() {
    let (mut w, steward, workers, node) = productive_farmers();
    // Food/45 = 40 and Wood/30 = 33.3: a real moderate imbalance,
    // but no emergency that should interrupt the entire workforce at once.
    reserves(&mut w, 1_800, 1_000, 30_000, 30_000);
    let idle = workers_near(&mut w, node.tile, 2);
    advance(&mut w, 40);
    assert_eq!(
        assigned(&w, steward, &workers, ResourceKind::Wood),
        0,
        "productive farmers keep their jobs under a moderate shortage"
    );
    assert!(assigned(&w, steward, &workers, ResourceKind::Food) >= 18);
    assert_eq!(
        assigned(&w, steward, &idle, ResourceKind::Wood),
        2,
        "new idle workers still respond within two game seconds"
    );
}

#[test]
fn reserve_sends_idle_workers_for_wood_when_all_the_timber_is_kept() {
    let (mut w, steward, _, node) = productive_farmers();
    reserves(&mut w, 10, 50_000, 10, 10);
    w.issue_manager_reserve(PlayerId(0), None).unwrap();
    reserves(&mut w, 1_800, 50_000, 30_000, 30_000);
    let idle = workers_near(&mut w, node.tile, 2);
    advance(&mut w, 40);
    assert_eq!(assigned(&w, steward, &idle, ResourceKind::Wood), 2);
}
