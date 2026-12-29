use super::*;

#[test]
fn clustered_towns_leave_room_for_a_distant_foundation() {
    let (mut w, first) = world_with_provinces([1, 2]);
    governor_at(&mut w, first);
    let ticks = 12 * tick_hz(&w);
    advance(&mut w, ticks);
    let towns: Vec<_> = w
        .player_buildings_of(P0, BuildingKind::TownCenter)
        .collect();
    assert_eq!(towns.len(), 3);
    let new = towns
        .iter()
        .find(|t| !t.is_complete())
        .unwrap()
        .footprint
        .min;
    assert!(new.x < 128);
    assert!((new.x - 90).pow(2) + (new.y - 90).pow(2) >= 64 * 64);
    assert_eq!(
        towns
            .iter()
            .filter(|t| t.queued_units().any(|k| k == UnitKind::Steward))
            .count(),
        1
    );

    let site = towns.iter().find(|t| !t.is_complete()).unwrap().id;
    drop(towns);
    assert!(
        w.economy
            .builders
            .values()
            .any(|task| task.building == site)
    );
    // Allow the walk across the province plus 150 seconds of construction.
    for _ in 0..(600 * tick_hz(&w)) {
        if w.building(site).unwrap().is_complete() {
            return;
        }
        w.advance();
    }
    panic!("no worker finished the distant town");
}
