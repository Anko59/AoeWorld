use super::*;
use aoe_core::TileRect;

#[test]
fn stock_unit_class_effects_change_live_projectile_damage() {
    let config = WorldConfig::new(100, 100, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    let [bow, horse] = [PlayerId(0), PlayerId(1)];
    let mut attacker = CivilisationRules::new(1);
    let mut archer = *crate::unit_combat(UnitKind::Archer);
    archer.attack = 4;
    attacker.set_unit(archer);
    attacker.set_unit_damage(
        UnitKind::Archer,
        NativeDamage {
            attacks: vec![(3, 4), (8, 11)],
            ..NativeDamage::default()
        },
    );
    attacker.set_stock_unit_effects(
        UnitKind::Archer,
        vec![NativeUnitEffect {
            tech: Tech::CastleAge,
            stat: NativeUnitStat::Attack(8),
            change: NativeStatChange::Add(300),
        }],
    );
    let mut defender = CivilisationRules::new(2);
    defender.set_unit_damage(
        UnitKind::Knight,
        NativeDamage {
            base_armour: 1_000,
            armours: vec![(3, 2), (8, 6)],
            ..NativeDamage::default()
        },
    );
    defender.set_stock_unit_effects(
        UnitKind::Knight,
        vec![NativeUnitEffect {
            tech: Tech::CastleAge,
            stat: NativeUnitStat::Armour(8),
            change: NativeStatChange::Add(100),
        }],
    );
    for (player, rules, x) in [(bow, attacker, 15), (horse, defender, 80)] {
        world.set_civilisation_rules(player, rules).unwrap();
        world
            .insert_building(
                player,
                BuildingKind::House,
                TileRect::from_xywh(x, 70, 2, 2),
                true,
            )
            .unwrap();
        world.complete_research(player, Tech::CastleAge, &mut Vec::new());
    }
    let archer = world
        .spawn_kind(bow, UnitKind::Archer, position(22, 20))
        .unwrap();
    let knight = world
        .spawn_kind(horse, UnitKind::Knight, position(25, 20))
        .unwrap();
    let hp = world.unit(knight).unwrap().hp;
    world.issue_attack(bow, archer, knight).unwrap();
    for _ in 0..30 {
        world.advance();
        if world.projectiles().next().is_some() {
            break;
        }
    }
    assert_eq!(
        world.projectiles().next().unwrap().native_projectile_id(),
        crate::dat_projectile(UnitKind::Archer).map(|p| p.id)
    );
    let bytes = postcard::to_allocvec(&world.snapshot([0; 32]).unwrap()).unwrap();
    let snapshot = postcard::from_bytes(&bytes).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    for _ in 0..50 {
        world.advance();
        if world.unit(knight).unwrap().hp != hp {
            break;
        }
    }
    assert_eq!(world.unit(knight).unwrap().hp, hp - 9);
}
