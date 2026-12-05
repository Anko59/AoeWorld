use super::*;
use aoe_core::TileRect;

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

#[test]
fn only_an_enemy_raze_credits_the_configured_building_cost() {
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let [attacker, defender] = [PlayerId(0), PlayerId(1)];
    let mut attack_rules = CivilisationRules::new(1);
    attack_rules.set_raze_reward(BuildingKind::House, 2_500);
    world
        .set_civilisation_rules(attacker, attack_rules)
        .unwrap();
    let mut defend_rules = CivilisationRules::new(2);
    defend_rules.set_building(
        BuildingKind::House,
        BuildingBaseline {
            cost: Stockpile {
                wood: 30,
                ..Stockpile::default()
            },
            seconds: 5,
            hp: 100,
            los: 4,
            footprint: [2, 2],
            melee_armour: 0,
            pierce_armour: 0,
            attack: None,
        },
    );
    world
        .set_civilisation_rules(defender, defend_rules)
        .unwrap();
    world
        .initialize_village(attacker, TileCoord::new(30, 30))
        .unwrap();
    let site = |world: &mut GameWorld, x| {
        world
            .insert_building(
                defender,
                BuildingKind::House,
                TileRect::from_xywh(x, 32, 2, 2),
                true,
            )
            .unwrap()
    };
    let before = world.player_economy(attacker).unwrap().stockpile.wood;
    let dismantled = site(&mut world, 47);
    world.issue_delete(defender, &[dismantled]).unwrap();
    assert_eq!(
        world.player_economy(attacker).unwrap().stockpile.wood,
        before
    );
    for (x, reward) in [(55, 7), (65, 15)] {
        let house = site(&mut world, x);
        world.building_mut(house).unwrap().hp = 1;
        let militia = world.spawn_militia(attacker, position(x - 1, 32)).unwrap();
        world.issue_attack(attacker, militia, house).unwrap();
        for _ in 0..120 {
            world.advance();
            if world.building(house).is_none() {
                break;
            }
        }
        assert!(world.building(house).is_none());
        assert_eq!(
            world.player_economy(attacker).unwrap().stockpile.wood,
            before + reward
        );
    }
}
