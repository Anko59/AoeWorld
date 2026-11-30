use super::*;

#[test]
fn native_classes_use_signed_amounts_zero_entries_and_default_armour() {
    let attacker = NativeDamage {
        attacks: vec![(4, 9), (3, 0), (8, 5), (27, 5), (41, -2)],
        ..NativeDamage::default()
    };
    let defender = NativeDamage {
        armours: vec![(4, 4), (3, -2), (8, 0), (27, 8), (41, -5)],
        base_armour: 1_000,
        ..NativeDamage::default()
    };
    assert_eq!(attacker.damage_against(&defender), 15);
    let defender = NativeDamage {
        armours: vec![(4, 4)],
        ..defender
    };
    assert_eq!(attacker.damage_against(&defender), 5);
}

#[test]
fn native_classes_are_used_in_projectile_combat_after_restore() {
    let config = WorldConfig::new(100, 100, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    let bow = PlayerId(0);
    let horse = PlayerId(1);
    let mut attacker = CivilisationRules::new(1);
    let mut stats = *crate::unit_combat(UnitKind::Archer);
    stats.attack = 4;
    attacker.set_unit(stats);
    attacker.set_unit_damage(
        UnitKind::Archer,
        NativeDamage {
            attacks: vec![(3, 4), (4, 0), (8, 11)],
            ..NativeDamage::default()
        },
    );
    let mut defender = CivilisationRules::new(2);
    let mut stats = *crate::unit_combat(UnitKind::Knight);
    stats.melee_armour = -1;
    defender.set_unit(stats);
    defender.set_unit_damage(
        UnitKind::Knight,
        NativeDamage {
            base_armour: 1_000,
            armours: vec![(3, 2), (4, -1), (8, 6)],
            ..NativeDamage::default()
        },
    );
    world.set_civilisation_rules(bow, attacker).unwrap();
    world.set_civilisation_rules(horse, defender).unwrap();
    let archer = world
        .spawn_kind(bow, UnitKind::Archer, position(22, 20))
        .unwrap();
    let knight = world
        .spawn_kind(horse, UnitKind::Knight, position(25, 20))
        .unwrap();
    world.issue_attack(bow, archer, knight).unwrap();
    for _ in 0..30 {
        world.advance();
        if world.projectiles().next().is_some() {
            break;
        }
    }
    assert!(world.projectiles().next().is_some());
    let bytes = postcard::to_allocvec(&world.snapshot([0; 32]).unwrap()).unwrap();
    let snapshot = postcard::from_bytes(&bytes).unwrap();
    let mut restored = GameWorld::new(config).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.projectiles().next(), world.projectiles().next());
    let before = world.unit(knight).unwrap().hp;
    for _ in 0..15 {
        world.advance();
        restored.advance();
        if restored.unit(knight).unwrap().hp != before {
            break;
        }
    }
    assert_eq!(restored.unit(knight).unwrap().hp, before - 8);
    assert_eq!(
        restored.unit(knight).unwrap().hp,
        world.unit(knight).unwrap().hp
    );
    assert_eq!(
        restored.unit(knight).unwrap().last_hit,
        world.unit(knight).unwrap().last_hit
    );
}

#[test]
fn imported_melee_projectile_releases_at_native_range_and_hits_melee_armour() {
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(83)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let player = PlayerId(0);
    let kind = UnitKind::from_imported_land(0).unwrap();
    let mut rules = CivilisationRules::new(42);
    let mut combat = *crate::unit_combat(UnitKind::Militia);
    combat.kind = kind;
    combat.attack = 8;
    combat.range = 3;
    rules.add_imported_unit(ImportedUnit {
        native_id: 3001,
        name: "Thrower".to_owned(),
        age: Age::Castle,
        combat,
        training_sites: vec![],
        required: None,
        counted_prerequisites: None,
        projectile: Some(ImportedProjectile {
            id: 3112,
            speed_hundredths: 650,
        }),
        windup_millis: Some(250),
        range_hundredths: [0, 260],
        death_millis: None,
    });
    rules.set_unit_damage(
        kind,
        NativeDamage {
            attacks: vec![(4, 8), (8, 5)],
            ..Default::default()
        },
    );
    world.set_civilisation_rules(player, rules).unwrap();
    let from = position(20, 20);
    let thrower = world.spawn_kind(player, kind, from).unwrap();
    let knight = world
        .spawn_kind(PlayerId(1), UnitKind::Knight, position(22, 20))
        .unwrap();
    let hp = world.unit(knight).unwrap().hp;
    world.issue_attack(player, thrower, knight).unwrap();
    for _ in 0..20 {
        world.advance();
        if let Some(shot) = world.projectiles().next() {
            assert_eq!(shot.from, from);
            assert_eq!(shot.native_projectile_id(), Some(3112));
            break;
        }
    }
    assert!(world.projectiles().next().is_some());
    for _ in 0..15 {
        world.advance();
        if world.unit(knight).unwrap().hp < hp {
            break;
        }
    }
    assert_eq!(world.unit(knight).unwrap().hp, hp - 11);
}

#[test]
fn native_building_armour_survives_transfer_to_a_seat_without_its_profile() {
    let config = WorldConfig::new(100, 100, Seed(91)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    let player = PlayerId(0);
    let kind = BuildingKind::from_imported_slot(0).unwrap();
    let mut rules = CivilisationRules::new(3);
    rules.add_imported_building(
        kind,
        ImportedBuilding {
            native_id: 3000,
            name: "Stockade".into(),
            age: Age::Feudal,
            baseline: BuildingBaseline {
                cost: Stockpile::default(),
                seconds: 1,
                hp: 100,
                los: 3,
                footprint: [2, 3],
                melee_armour: 0,
                pierce_armour: 2,
                attack: None,
            },
            required: None,
            population_support: 0,
            garrison: 0,
            accepts: [false; 4],
            shoreline: false,
            projectile: None,
        },
    );
    rules.set_building_damage(
        kind,
        NativeDamage {
            base_armour: 1_000,
            armours: vec![(3, 2), (11, -3)],
            ..Default::default()
        },
    );
    rules.set_unit_damage(
        UnitKind::Archer,
        NativeDamage {
            attacks: vec![(3, 4), (11, 4)],
            ..Default::default()
        },
    );
    world.set_civilisation_rules(player, rules).unwrap();
    let archer = world
        .spawn_kind(player, UnitKind::Archer, position(42, 41))
        .unwrap();
    // A conquered building uses the winner's seat while keeping its native kind.
    let building = world
        .insert_building(
            PlayerId(1),
            kind,
            aoe_core::TileRect::from_xywh(44, 40, 2, 3),
            true,
        )
        .unwrap();
    world.issue_attack(player, archer, building).unwrap();
    for _ in 0..40 {
        world.advance();
        if world.building(building).unwrap().hp < 100 {
            break;
        }
    }
    assert_eq!(world.building(building).unwrap().hp, 91);
}
