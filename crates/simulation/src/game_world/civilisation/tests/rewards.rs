use super::*;

#[test]
fn a_death_refund_preserves_fractional_value_across_save_and_resume() {
    let cfg = WorldConfig::new(100, 100, Seed(21)).unwrap();
    let mut world = GameWorld::new(cfg).unwrap();
    let player = PlayerId(0);
    let mut rules = CivilisationRules::new(1);
    rules.set_death_refund(UnitKind::Villager, 1_500);
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(30, 30))
        .unwrap();
    let villagers: Vec<_> = world
        .units()
        .filter(|unit| unit.kind == UnitKind::Villager)
        .map(|unit| unit.id)
        .collect();
    let before = world.player_economy(player).unwrap().stockpile.food;
    world.issue_delete(player, &villagers[..1]).unwrap();
    assert_eq!(
        world.player_economy(player).unwrap().stockpile.food,
        before + 7
    );
    assert_eq!(world.combat_resources_credited(), 7);

    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(cfg).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert!(restored.issue_delete(player, &villagers[..1]).is_err());
    restored.issue_delete(player, &villagers[1..2]).unwrap();
    assert_eq!(
        restored.player_economy(player).unwrap().stockpile.food,
        before + 15
    );
    assert_eq!(restored.combat_resources_credited(), 8);
}
