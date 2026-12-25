//! A Steward and the wood its old buildings cost.
use super::*;

#[test]
fn a_steward_counts_the_wood_old_buildings_cost_as_spent() {
    let (mut w, town_center, steward) = active();
    let settings = StewardSettings {
        weights: [50, 50, 0, 0],
        ..w.steward_settings(steward).unwrap()
    };
    w.issue_steward_settings(PlayerId(0), steward, settings)
        .unwrap();
    crate::game_world::tests::economy::buildings::set_stock(&mut w, 100, 101, 0, 0);
    let ids: Vec<_> = w.buildings().map(|b| b.id).collect();
    for id in ids {
        w.upkeep_starts_at(id, u64::MAX);
    }
    assert_eq!(
        w.steward_favoured_resource(steward),
        Some(ResourceKind::Food)
    );
    w.upkeep_starts_at(town_center, 0);
    assert_eq!(
        w.steward_favoured_resource(steward),
        Some(ResourceKind::Wood)
    );
}
