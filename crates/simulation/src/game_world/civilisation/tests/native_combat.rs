use super::*;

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
        range_hundredths: [0, 260],
        unit_class: 6,
        stat_effects: vec![
            NativeUnitEffect {
                tech: Tech::Forging,
                stat: NativeUnitStat::Attack(4),
                change: NativeStatChange::Add(100),
            },
            NativeUnitEffect {
                tech: Tech::Arson,
                stat: NativeUnitStat::Attack(8),
                change: NativeStatChange::Add(200),
            },
        ],
    });
    rules.set_unit_timing(
        kind,
        crate::civilisation::UnitTiming {
            windup_millis: Some(250),
            death_millis: None,
        },
    );
    rules.set_unit_damage(
        kind,
        NativeDamage {
            attacks: vec![(4, 8), (8, 5)],
            ..Default::default()
        },
    );
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(35, 35))
        .unwrap();
    let defender = PlayerId(1);
    let knight_kind = UnitKind::from_imported_land(1).unwrap();
    let mut rules = CivilisationRules::new(43);
    let mut combat = *crate::unit_combat(UnitKind::Knight);
    combat.kind = knight_kind;
    rules.add_imported_unit(ImportedUnit {
        native_id: 3002,
        name: "Rider".to_owned(),
        age: Age::Castle,
        combat,
        training_sites: vec![],
        required: None,
        counted_prerequisites: None,
        projectile: None,
        range_hundredths: [0, 0],
        unit_class: 6,
        stat_effects: vec![NativeUnitEffect {
            tech: Tech::ScaleBardingArmor,
            stat: NativeUnitStat::Armour(4),
            change: NativeStatChange::Add(100),
        }],
    });
    rules.set_unit_damage(
        knight_kind,
        NativeDamage {
            base_armour: 1_000,
            attacks: vec![(4, combat.attack as i16)],
            armours: vec![(4, combat.melee_armour), (8, 0)],
            ..NativeDamage::default()
        },
    );
    world.set_civilisation_rules(defender, rules).unwrap();
    world
        .initialize_village(defender, TileCoord::new(70, 70))
        .unwrap();
    let mut changed = Vec::new();
    world.complete_research(player, Tech::Forging, &mut changed);
    world.complete_research(defender, Tech::ScaleBardingArmor, &mut changed);
    let from = position(20, 20);
    let thrower = world.spawn_kind(player, kind, from).unwrap();
    let knight = world
        .spawn_kind(defender, knight_kind, position(22, 20))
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
    world.complete_research(player, Tech::Arson, &mut changed);
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(world.config).unwrap();
    restored
        .restore_snapshot(
            &postcard::from_bytes(&postcard::to_allocvec(&snapshot).unwrap()).unwrap(),
            [0; 32],
            &|| false,
        )
        .unwrap();
    assert_eq!(world.projectiles().next(), restored.projectiles().next());
    for _ in 0..15 {
        world.advance();
        restored.advance();
        if world.unit(knight).unwrap().hp < hp {
            break;
        }
    }
    assert_eq!(world.unit(knight).unwrap().hp, hp - 11);
    assert_eq!(restored.unit(knight).unwrap().hp, hp - 11);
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

#[test]
fn fletching_updates_an_imported_foot_archers_attack_range_and_sight() {
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(117)).unwrap()).unwrap();
    let player = PlayerId(0);
    let kind = UnitKind::from_imported_land(0).unwrap();
    let mut rules = CivilisationRules::new(42);
    let mut combat = *crate::unit_combat(UnitKind::Archer);
    combat.kind = kind;
    rules.add_imported_unit(ImportedUnit {
        native_id: 3001,
        name: "Marsh bowman".to_owned(),
        age: Age::Feudal,
        combat,
        training_sites: vec![],
        required: None,
        counted_prerequisites: None,
        projectile: None,
        range_hundredths: [0, u16::from(combat.range) * 100],
        unit_class: 6,
        stat_effects: [
            NativeUnitStat::Attack(3),
            NativeUnitStat::Range,
            NativeUnitStat::DisplayedRange,
            NativeUnitStat::LineOfSight,
        ]
        .map(|stat| NativeUnitEffect {
            tech: Tech::Fletching,
            stat,
            change: NativeStatChange::Add(100),
        })
        .into_iter()
        .chain([
            NativeUnitEffect {
                tech: Tech::PaddedArcherArmor,
                stat: NativeUnitStat::Armour(3),
                change: NativeStatChange::Add(100),
            },
            NativeUnitEffect {
                tech: Tech::Bloodlines,
                stat: NativeUnitStat::HitPoints,
                change: NativeStatChange::Add(2_000),
            },
        ])
        .collect(),
    });
    rules.set_unit_damage(
        kind,
        NativeDamage {
            attacks: vec![(3, combat.attack as i16)],
            armours: vec![(3, 0), (15, 0)],
            ..NativeDamage::default()
        },
    );
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(20, 20))
        .unwrap();
    let unit = world.spawn_kind(player, kind, position(55, 55)).unwrap();
    let sight_edge = TileCoord::new(56 + i32::from(combat.los), 55);
    assert_ne!(
        world.visibility(player, sight_edge),
        crate::TileVisibility::Visible
    );
    let mut changed = Vec::new();
    world.complete_research(player, Tech::FeudalAge, &mut changed);
    world.complete_research(player, Tech::Fletching, &mut changed);
    assert_eq!(
        world.visibility(player, sight_edge),
        crate::TileVisibility::Visible
    );
    let researched = world.unit_stats(unit).unwrap();
    let tile = i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
    assert_eq!(
        world.native_attack_ranges(player, &researched).1,
        i64::from(combat.range + 1) * tile
    );
    assert_eq!(
        world
            .unit_observer_with(&world.unit(unit).unwrap(), world.player_economy(player))
            .unwrap()
            .2,
        combat.los + 1
    );
    assert_eq!(
        (researched.attack, researched.range, researched.los),
        (combat.attack + 1, combat.range + 1, combat.los + 1)
    );

    let index = world.lookup[&unit];
    world.units[index].state.hp -= 5;
    changed.clear();
    world.complete_research(player, Tech::PaddedArcherArmor, &mut changed);
    world.complete_research(player, Tech::Bloodlines, &mut changed);
    assert_eq!(
        world.unit_stats(unit).unwrap().pierce_armour,
        combat.pierce_armour + 1
    );
    assert_eq!(world.unit_stats(unit).unwrap().hp, combat.hp + 20);
    assert_eq!(world.unit(unit).unwrap().hp, combat.hp + 15);
    assert!(changed.contains(&unit));
    let trained = world.spawn_kind(player, kind, position(27, 25)).unwrap();
    assert_eq!(world.unit(trained).unwrap().hp, combat.hp + 20);

    let bytes = world.native_browser_content(player).unwrap().encode();
    let browser = NativeBrowserContent::decode(&bytes).unwrap();
    let techs = world.player_economy(player).unwrap().researched;
    let display = browser.unit_combat(player, kind, techs).unwrap();
    assert_eq!(display.attack, researched.attack);
    assert_eq!(display.range, researched.range);
    assert_eq!(display.pierce_armour, combat.pierce_armour + 1);
}

#[test]
fn the_seats_attack_delay_changes_when_a_standard_archer_fires() {
    fn first_shot(windup_millis: Option<u16>) -> u32 {
        let config = WorldConfig::new(100, 100, Seed(11)).unwrap();
        let mut world = GameWorld::new(config).unwrap();
        world.set_fog_disabled(true);
        let player = PlayerId(0);
        let mut rules = CivilisationRules::new(1);
        rules.set_unit_timing(
            UnitKind::Archer,
            UnitTiming {
                windup_millis,
                death_millis: None,
            },
        );
        world.set_civilisation_rules(player, rules).unwrap();
        let archer = world
            .spawn_kind(player, UnitKind::Archer, position(22, 20))
            .unwrap();
        let knight = world
            .spawn_kind(PlayerId(1), UnitKind::Knight, position(25, 20))
            .unwrap();
        world.issue_attack(player, archer, knight).unwrap();
        (1..=30)
            .find(|_| {
                world.advance();
                world
                    .projectiles()
                    .any(|shot| shot.from == position(22, 20))
            })
            .expect("the archer fires")
    }

    assert!(first_shot(Some(500)) > first_shot(None));
}
