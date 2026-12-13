//! Team attack and armour bonuses reach the provider and its mutual allies.
use super::*;
use aoe_core::{DiplomaticStance, TileRect};

#[test]
fn team_attack_bonuses_follow_alliances_and_restore() {
    let config = WorldConfig::new(100, 100, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let [a, b] = [PlayerId(0), PlayerId(1)];
    let mut rules = CivilisationRules::new(8);
    rules.set_team_unit_stats(
        UnitKind::Knight,
        vec![(NativeUnitStat::Attack(15), NativeStatChange::Add(200))],
    );
    world.set_civilisation_rules(b, rules).unwrap();
    world
        .set_civilisation_rules(a, CivilisationRules::new(9))
        .unwrap();
    for (player, x) in [(a, 20), (b, 70)] {
        world
            .insert_building(
                player,
                BuildingKind::House,
                TileRect::from_xywh(x, 30, 2, 2),
                true,
            )
            .unwrap();
    }
    let attack = |world: &GameWorld, player| {
        world.team_stat(player, UnitKind::Knight, NativeUnitStat::Attack(15), 0)
    };
    assert_eq!(attack(&world, b), 2, "the provider has its own team bonus");
    assert_eq!(attack(&world, a), 0);
    assert!(world.team_attack_classes(a, UnitKind::Knight).is_empty());
    world
        .set_diplomatic_stance(a, b, DiplomaticStance::Ally)
        .unwrap();
    assert_eq!(attack(&world, a), 2);
    assert_eq!(world.team_attack_classes(a, UnitKind::Knight), vec![15]);
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(config).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(attack(&restored, a), 2);
    restored
        .set_diplomatic_stance(a, b, DiplomaticStance::Neutral)
        .unwrap();
    assert_eq!(attack(&restored, a), 0);
}
