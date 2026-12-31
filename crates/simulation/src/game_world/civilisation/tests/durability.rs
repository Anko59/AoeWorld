use super::*;
use aoe_core::TileRect;

#[test]
fn native_building_durability_updates_existing_and_new_structures() {
    let cfg = WorldConfig::new(100, 100, Seed(19)).unwrap();
    let mut world = GameWorld::new(cfg).unwrap();
    world.set_fog_disabled(true);
    let player = PlayerId(0);
    let imported = BuildingKind::from_imported_slot(0).unwrap();
    let mut rules = CivilisationRules::new(1);
    rules.add_imported_building(
        imported,
        ImportedBuilding {
            native_id: 3200,
            name: "Watch post".to_owned(),
            age: Age::Feudal,
            baseline: BuildingBaseline {
                cost: Stockpile::default(),
                seconds: 1,
                hp: 100,
                los: 4,
                footprint: [2, 2],
                melee_armour: 0,
                pierce_armour: 0,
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
    let tech = Tech::from_imported_slot(0).unwrap();
    rules.add_imported_research(
        tech,
        ImportedResearch {
            native_id: 1401,
            name: "Fortified timbers".to_owned(),
            site: BuildingKind::Castle,
            age: Age::Feudal,
            baseline: ResearchBaseline {
                cost: Stockpile::default(),
                seconds: 1,
                requirement: None,
            },
            upgrades: vec![],
        },
    );
    for kind in [BuildingKind::House, imported] {
        rules.set_building_durability(
            kind,
            vec![
                NativeUnitEffect {
                    tech: Tech::FeudalAge,
                    stat: NativeUnitStat::HitPoints,
                    change: NativeStatChange::Multiply(12_000),
                },
                NativeUnitEffect {
                    tech,
                    stat: NativeUnitStat::HitPoints,
                    change: NativeStatChange::Add(2_000),
                },
                NativeUnitEffect {
                    tech,
                    stat: NativeUnitStat::Armour(11),
                    change: NativeStatChange::Add(400),
                },
                NativeUnitEffect {
                    tech,
                    stat: NativeUnitStat::Armour(4),
                    change: NativeStatChange::Add(200),
                },
            ],
        );
    }
    world.set_civilisation_rules(player, rules).unwrap();
    let place = |world: &mut GameWorld, kind, x| {
        world
            .insert_building(player, kind, TileRect::from_xywh(x, 20, 2, 2), true)
            .unwrap()
    };
    let house = place(&mut world, BuildingKind::House, 10);
    world.building_mut(house).unwrap().hp -= 10;
    world.complete_research(player, Tech::FeudalAge, &mut Vec::new());
    let h = world.building(house).unwrap();
    assert_eq!(
        h.max_hp,
        BuildingKind::House.age_stats(Age::Feudal).0 * 6 / 5
    );
    assert_eq!(h.hp, h.max_hp - 10);

    let post = place(&mut world, imported, 20);
    assert_eq!(world.building(post).unwrap().max_hp, 120);
    world.complete_research(player, tech, &mut Vec::new());
    assert_eq!(world.building(post).unwrap().max_hp, 140);
    let later = place(&mut world, imported, 30);
    assert_eq!(world.building(later).unwrap().max_hp, 140);

    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(cfg).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.building(later).unwrap().max_hp, 140);
    let effects = restored.building_durability(player, imported);
    assert_eq!(
        native_stat_value(effects, NativeUnitStat::Armour(11), tech.bit(), 0),
        400
    );

    let opponent = PlayerId(1);
    let attacker = restored
        .spawn_kind(opponent, UnitKind::Militia, position(29, 20))
        .unwrap();
    restored.issue_attack(opponent, attacker, later).unwrap();
    for _ in 0..100 {
        restored.advance();
        if restored.building(later).unwrap().hp < 140 {
            break;
        }
    }
    assert_eq!(restored.building(later).unwrap().hp, 138);
}

#[test]
fn native_fortification_research_extends_live_sight_and_modifies_only_own_weapons() {
    let cfg = WorldConfig::new(100, 100, Seed(19)).unwrap();
    let mut world = GameWorld::new(cfg).unwrap();
    let owner = PlayerId(0);
    let kind = BuildingKind::WatchTower;
    let mut rules = CivilisationRules::new(1);
    let tech = Tech::from_imported_slot(0).unwrap();
    rules.add_imported_research(
        tech,
        ImportedResearch {
            native_id: 1401,
            name: "Hill sentinels".to_owned(),
            site: BuildingKind::Castle,
            age: Age::Feudal,
            baseline: ResearchBaseline {
                cost: Stockpile::default(),
                seconds: 1,
                requirement: None,
            },
            upgrades: vec![],
        },
    );
    let effect = |stat, change| NativeUnitEffect { tech, stat, change };
    rules.set_building_durability(
        kind,
        vec![
            effect(NativeUnitStat::Range, NativeStatChange::Add(200)),
            effect(NativeUnitStat::LineOfSight, NativeStatChange::Add(400)),
            effect(NativeUnitStat::Attack(3), NativeStatChange::Add(300)),
            effect(NativeUnitStat::Reload, NativeStatChange::Multiply(7500)),
        ],
    );
    world.set_civilisation_rules(owner, rules).unwrap();
    let tower = world
        .insert_building(owner, kind, TileRect::from_xywh(30, 30, 1, 1), true)
        .unwrap();
    let x = 32 + i32::from(world.building(tower).unwrap().los);
    let edge = TileRect::from_xywh(x, 30, 1, 1);
    assert!(!world.building_visible_to(owner, edge));
    let before = world.building_attack(owner, kind).unwrap();
    world.complete_research(owner, tech, &mut Vec::new());
    assert!(world.building_visible_to(owner, edge));
    let after = world.building_attack(owner, kind).unwrap();
    assert_eq!(after.range, before.range + 2);
    assert_eq!(after.attack, before.attack + 3);
    assert_eq!(
        after.period_centiseconds,
        before.period_centiseconds * 3 / 4
    );
    assert_eq!(world.building_attack(PlayerId(1), kind), Some(before));
}

#[test]
fn public_commands_reach_building_hp_and_naval_speed_in_order() {
    let kind = BuildingKind::Barracks;
    let base = u32::from(kind.age_stats(Age::Imperial).0);
    let hp = crate::building_max_hp(
        kind,
        Age::Imperial,
        Tech::Masonry.bit() | Tech::Architecture.bit(),
    );
    assert_eq!(u32::from(hp), (base * 121 + 50) / 100);
    let effects = CivilisationRules::public().building_durability(kind);
    assert_eq!(
        native_stat_value(
            effects,
            NativeUnitStat::Armour(11),
            Tech::Masonry.bit() | Tech::Architecture.bit(),
            0
        ),
        300
    );
    let cog = Catalogue(None).unit(UnitKind::TradeCog).unwrap();
    let naval = Tech::ClinkerConstruction.bit() | Tech::CarvelHull.bit();
    assert_eq!(cog.combat_at(naval).speed_hundredths, Some(199));
    assert_eq!(
        cog.combat_at(naval | Tech::Caravan.bit()).speed_hundredths,
        Some(238)
    );
}

#[test]
fn public_commands_reach_siege_armour_once() {
    fn damage(researched: bool) -> u16 {
        let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(19)).unwrap()).unwrap();
        let owner = PlayerId(0);
        let mut rules = CivilisationRules::new(7);
        rules.set_building_durability(
            BuildingKind::Barracks,
            vec![NativeUnitEffect {
                tech: Tech::Masonry,
                stat: NativeUnitStat::Armour(11),
                change: NativeStatChange::Add(300),
            }],
        );
        world.set_civilisation_rules(owner, rules).unwrap();
        let target = world
            .insert_building(
                owner,
                BuildingKind::Barracks,
                TileRect::from_xywh(30, 30, 3, 3),
                true,
            )
            .unwrap();
        if researched {
            world.complete_research(owner, Tech::Masonry, &mut Vec::new());
        }
        let ram = world
            .spawn_kind(PlayerId(1), UnitKind::BatteringRam, position(29, 30))
            .unwrap();
        let initial = world.building(target).unwrap().hp;
        world.issue_attack(PlayerId(1), ram, target).unwrap();
        for _ in 0..100 {
            world.advance();
            let hp = world.building(target).unwrap().hp;
            if hp < initial {
                return initial - hp;
            }
        }
        panic!("no ram strike");
    }
    assert_eq!(damage(false) - damage(true), 3);
}
