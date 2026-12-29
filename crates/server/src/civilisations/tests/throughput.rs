use super::{imported::unit, *};
use aoe_simulation::UnitKind;

#[test]
fn the_team_research_timer_applies_to_mutual_allies_without_speeding_up_training() {
    use aoe_core::{DiplomaticStance, PlayerId, Seed, TileCoord, WorldConfig};

    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(83, "Villager", 1, None, None));
    civ.team = vec![(1, 86, 0, -1, 0.8)];
    let catalog = catalog_for(vec![civ]);
    let config = WorldConfig::new(100, 100, Seed(1)).unwrap();
    let mut world = aoe_simulation::GameWorld::new(config).unwrap();
    let [owner, ally, stranger] = [PlayerId(0), PlayerId(1), PlayerId(2)];
    world
        .set_civilisation_rules(owner, catalog.civs[&1].1.clone())
        .unwrap();
    for (player, start) in [
        (owner, TileCoord::new(20, 20)),
        (ally, TileCoord::new(60, 20)),
        (stranger, TileCoord::new(20, 60)),
    ] {
        world.initialize_village(player, start).unwrap();
    }
    world
        .set_diplomatic_stance(owner, ally, DiplomaticStance::Ally)
        .unwrap();
    world.introduce(stranger, owner);
    world.offer_alliance(stranger, owner).unwrap();
    assert!(world.offered_alliance(stranger, owner));

    let hz = u64::from(config.tick_hz);
    for (player, rate) in [(owner, 80), (ally, 80), (stranger, 100)] {
        let center = world
            .buildings()
            .find(|center| center.player == player && center.kind == BuildingKind::TownCenter)
            .unwrap()
            .id;
        world
            .issue_train(player, center, UnitKind::Villager)
            .unwrap();
        world.issue_research(player, center, Tech::Loom).unwrap();
        let town = world.building(center).unwrap();
        let queue = &town.production_queue;
        assert_eq!(
            queue[0].total_ticks,
            hz * u64::from(aoe_simulation::VILLAGE_RULES.villager_training_seconds)
        );
        assert_eq!(
            queue[1].total_ticks,
            hz * u64::from(aoe_simulation::TECH_RULES[Tech::Loom as usize].seconds) * rate / 100
        );
    }
}
