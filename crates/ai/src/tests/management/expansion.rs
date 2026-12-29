//! Expansion survives what #2037 made fatal: unreachable footprints, a
//! foundation nobody finishes, and a fresh threat on the way.
use aoe_sdk::BuildingKind;

use super::{Sent, kingdom};

use crate::play::management::ManagementManager;

/// Town Center origin of the realm: its first center.
fn origin(realm: &mut super::Kingdom) -> (i32, i32) {
    realm.world.town_center_center()
}

#[test]
fn a_footprint_the_builders_cannot_reach_falls_through_to_the_next_site() {
    let mut realm = kingdom(180, 4);
    let start = origin(&mut realm);
    // Builders cannot walk to the far south; the centre of the
    // settlement (the origin of the search) reaches everywhere.
    realm.world.route_fn = Some(Box::new(move |from, to| {
        (from == start || to.1 <= start.1 + 20).then(|| vec![to])
    }));
    let tape = realm.tape();
    let mut ctx = realm.ctx();
    ManagementManager::default().expand(&mut ctx).unwrap();
    let builds = tape.orders().builds();
    assert_eq!(builds.len(), 1, "one site in the same decision: {builds:?}");
    assert!(
        builds[0].1.1 <= start.1 + 20,
        "the unreachable southern site was passed over: {builds:?}"
    );
}

#[test]
fn isolated_town_skips_inaccessible_local_and_distant_timber() {
    for x in [80, 160] {
        let mut realm = kingdom(60, 1);
        realm.economy().wood = 350;
        realm.world.route_fn = Some(Box::new(|a, b| (b.0 < 70).then_some(vec![a, b])));
        realm.world.nodes = [(x, 52), (52, 190)]
            .into_iter()
            .map(|tile| crate::tests::fake::node(tile.0 as u64, aoe_sdk::ResourceKind::Wood, tile))
            .collect();
        ManagementManager::default()
            .expand(&mut realm.ctx())
            .unwrap();
        assert_eq!(
            realm.tape().orders().builds(),
            [(BuildingKind::TownCenter, (55, 193))]
        );
    }
}

/// Its other old buildings still cost wood; it does not wait for their bill.
#[test]
fn a_realm_that_lost_its_town_center_rebuilds_it_before_saving_for_the_wood_bill() {
    let price = crate::roster::building_price(BuildingKind::TownCenter)[1];
    for (standing, wood, ordered) in [(0, price, 1), (1, price + 75, 0), (1, price + 76, 1)] {
        let mut realm = kingdom(180, 1);
        if standing == 0 {
            let center = BuildingKind::TownCenter;
            realm.world.buildings.retain(|b| b.kind != center);
        }
        realm.economy().wood = wood;
        realm.economy().wood_upkeep_per_minute = 76;
        let tape = realm.tape();
        ManagementManager::default()
            .expand(&mut realm.ctx())
            .unwrap();
        let builds = tape.orders().builds();
        assert_eq!(builds.len(), ordered, "{standing} standing, {wood} wood");
    }
}
