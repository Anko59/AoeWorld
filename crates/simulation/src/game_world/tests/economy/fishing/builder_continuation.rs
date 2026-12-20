//! A builder the Steward lent to construction stays inside its realm when it
//! continues to the next foundation; one the player sent walks anywhere in
//! reach. The coast has water, so the realm has walking labels to cut.
use super::steward::domain;
use super::*;

/// Finish a house for a villager of the realm with one foundation left, eight
/// tiles away and cut off from the rest of the realm, and report whether the
/// villager continued to it.
fn continues_across_the_cut(lent: bool) -> bool {
    let mut w = coast();
    let shore = site(&w);
    let (_, steward) = domain(&mut w, shore);
    let worker = w
        .units()
        .find(|u| u.kind == UnitKind::Villager && u.player == PlayerId(0))
        .map(|u| u.id)
        .expect("the domain has a villager");
    let at = w.unit(worker).unwrap().position.tile_floor();
    let house = w
        .issue_build(
            PlayerId(0),
            &[worker],
            BuildingKind::House,
            TileCoord::new(at.x - 3, at.y),
            false,
        )
        .unwrap();
    let far = aoe_core::TileRect::from_xywh(at.x + 8, at.y, 2, 2);
    let target = w
        .insert_building(PlayerId(0), BuildingKind::House, far, false)
        .unwrap();
    // Everything within six tiles of the rectangle becomes its own region.
    assert!(
        w.steward_cut_territory(steward, Some(far)),
        "realm has labels"
    );
    if lent {
        // The player's order released the worker; this is a Steward's loan.
        // Dispatch does not hire a manual worker: only continuation is tried.
        let job = (steward, aoe_map::ResourceKind::Wood);
        w.economy.stewards.controlled.insert(worker, job);
        w.player_override(worker);
        w.economy.stewards.controlled.insert(worker, job);
        assert_eq!(w.steward_controller(worker), Some(steward));
        w.economy.dispatch.lent.insert(
            worker,
            (
                aoe_map::ResourceKind::Wood,
                crate::game_world::economy::WorkTarget::Node(u64::MAX),
            ),
        );
    }
    let total = w.economy.buildings[&house].work_total;
    w.building_mut(house).unwrap().work_done = total - 1;
    for _ in 0..120 {
        w.advance();
        if w.building(house).unwrap().is_complete() {
            break;
        }
    }
    assert!(w.building(house).unwrap().is_complete());
    w.economy
        .builders
        .get(&worker)
        .is_some_and(|job| job.building == target)
}

#[test]
fn a_lent_builder_does_not_continue_outside_its_stewards_realm() {
    assert!(!continues_across_the_cut(true));
}

#[test]
fn a_builder_the_player_sent_continues_outside_the_realm() {
    assert!(continues_across_the_cut(false));
}
