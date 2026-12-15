use super::*;

#[test]
fn a_prepaid_ship_cancels_for_its_original_cost_after_shipwright() {
    let mut f = fleet(Age::Imperial);
    let player = PlayerId(0);
    let before = f.world.player_economy(player).unwrap().stockpile;
    f.world
        .issue_train(player, f.dock, UnitKind::Galley)
        .unwrap();
    let entry = f.world.building(f.dock).unwrap().production_queue[0].id;
    finish(&mut f.world, Tech::Shipwright);
    f.world
        .issue_cancel_production(player, f.dock, entry, false)
        .unwrap();
    assert_eq!(f.world.player_economy(player).unwrap().stockpile, before);
}

#[test]
fn naval_purchases_count_only_accepted_warships() {
    for (kind, expected) in [(UnitKind::FishingShip, 0), (UnitKind::Galley, 1)] {
        let mut f = fleet(Age::Feudal);
        assert!(
            f.world
                .issue_train(PlayerId(0), f.dock, UnitKind::CannonGalleon)
                .is_err()
        );
        f.world.issue_train(PlayerId(0), f.dock, kind).unwrap();
        assert_eq!(f.world.counters()["warship_purchases"], expected);
    }
}
