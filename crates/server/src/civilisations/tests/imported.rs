use super::*;
use aoe_simulation::{Age, DamageKind, UnitKind};

#[test]
fn compiles_structure_durability_by_class_and_exact_object() {
    use aoe_simulation::civilisation::{NativeStatChange as Change, NativeUnitStat as Stat};

    let mut civ = invented(1, "Northlanders", true);
    let mut house = unit(70, "House", 1, None, None);
    house.kind = TreeKind::Building;
    house.node_type = Some("Building".into());
    civ.tree.push(house);
    civ.objects.insert(
        70,
        NativeObject {
            unit_class: 3,
            ..row(100)
        },
    );
    civ.age_passive[0] = vec![
        (5, -1, 3, 0, 1.2),
        (4, 70, -1, 8, 1026.0),
        (4, 71, -1, 0, 15.0),
    ];
    let mut research = unit(1401, "Fortified timbers", 3, None, None);
    research.kind = TreeKind::Tech;
    research.node_type = Some("UniqueTech".into());
    civ.tree.push(research);
    civ.research.insert(
        1401,
        NativeResearch {
            cost: Stockpile::default(),
            locations: vec![NativeLocation {
                building: 82,
                seconds: 12,
                button: 1,
            }],
            prerequisites: vec![],
            required_count: 0,
            commands: vec![(4, 70, -1, 0, 25.0)],
        },
    );

    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap();
    let profiles = catalog.chosen(&[1]);
    let unique = profiles[0]
        .imported_technologies()
        .find(|(_, row)| row.native_id == 1401)
        .unwrap()
        .0;
    let effects: Vec<_> = profiles[0]
        .building_durability(BuildingKind::House)
        .iter()
        .map(|effect| (effect.tech, effect.stat, effect.change))
        .collect();
    assert_eq!(
        effects,
        [
            (Tech::FeudalAge, Stat::HitPoints, Change::Multiply(12_000)),
            (Tech::FeudalAge, Stat::Armour(4), Change::Add(200)),
            (unique, Stat::HitPoints, Change::Add(2_500)),
        ]
    );
}

pub(super) fn unit(
    id: u16,
    name: &str,
    age: u8,
    link: Option<u16>,
    tech: Option<u16>,
) -> CivilisationTreeNode {
    CivilisationTreeNode {
        id,
        name: name.into(),
        kind: TreeKind::Unit,
        available: true,
        age: Some(age),
        building: Some(82),
        link,
        link_kind: Some("UniqueUnit".into()),
        trigger_tech: tech,
        node_type: Some("UniqueUnit".into()),
    }
}

pub(super) fn row(hp: i16) -> NativeObject {
    NativeObject {
        unit_class: 0,
        hp,
        los_hundredths: 500,
        footprint_hundredths: [100, 100],
        garrison: 0,
        housing: 0,
        enabled: true,
        death_millis: None,
        speed_hundredths: Some(120),
        cost: Stockpile {
            gold: 25,
            ..Default::default()
        },
        locations: vec![
            NativeLocation {
                building: 82,
                seconds: 17,
                button: 1,
            },
            NativeLocation {
                building: 12,
                seconds: 21,
                button: 2,
            },
        ],
        required_tech: None,
        combat: Some(NativeCombat {
            base_armour: 1000,
            attacks: vec![(4, 8), (8, 4)],
            armours: vec![(3, 1), (4, 0)],
            reload_centiseconds: 160,
            range_hundredths: 300,
            min_range_hundredths: 0,
            blast: Default::default(),
            accuracy: 100,
            windup_millis: Some(380),
            projectile: Some(aoe_simulation::civilisation::ImportedProjectile {
                id: 2048,
                speed_hundredths: 650,
            }),
        }),
    }
}

#[test]
fn all_seats_share_native_slots_and_compile_elite_effects_and_sites() {
    let mut a = invented(1, "Northlanders", true);
    let mut b = invented(2, "Riverfolk", true);
    let base = 2999;
    let elite = 3010;
    let upgrade = 1400;
    a.tree.push(unit(base, "Bog hunter", 3, None, None));
    a.tree.push(unit(
        elite,
        "Elite bog hunter",
        4,
        Some(base),
        Some(upgrade),
    ));
    a.objects.insert(base, row(65));
    a.objects.insert(elite, row(82));
    a.starting_scout_id = Some(base);
    a.research.insert(
        upgrade,
        NativeResearch {
            commands: vec![(3, base as i16, elite as i16, 0, 0.0)],
            cost: Stockpile {
                gold: 200,
                ..Default::default()
            },
            locations: vec![NativeLocation {
                building: 82,
                seconds: 80,
                button: 6,
            }],
            prerequisites: vec![103],
            required_count: 1,
        },
    );
    b.tree.push(unit(2990, "Highlander", 3, None, None));
    b.tree.push(unit(base, "Bog hunter", 3, None, None));
    b.objects.insert(2990, row(80));
    b.objects.insert(base, row(70));

    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![b, a],
        },
        Default::default(),
    )
    .unwrap();
    let profiles = catalog.chosen(&[1, 2]);
    let kind = UnitKind::from_imported_land(1).unwrap();
    let elite_kind = UnitKind::from_imported_land(2).unwrap();
    let native = profiles[0].imported_unit(kind).unwrap();
    assert_eq!(native.native_id, base);
    assert_eq!(native.age, Age::Castle);
    assert_eq!(native.combat.attack_kind, DamageKind::Melee);
    assert_eq!(native.projectile.unwrap().id, 2048);
    assert_eq!(native.windup_millis, Some(380));
    assert_eq!(native.training_sites[1].seconds, 21);
    assert_eq!(
        profiles[0].unit_damage(kind).unwrap().attacks,
        [(4, 8), (8, 4)]
    );
    assert_eq!(profiles[1].imported_unit(kind).unwrap().combat.hp, 70);
    let (tech, research) = profiles[0].imported_technologies().next().unwrap();
    assert_eq!(research.native_id, upgrade);
    assert_eq!(research.upgrades[0].from, kind);
    assert_eq!(research.upgrades[0].to, elite_kind);
    assert_eq!(
        profiles[0].imported_unit(elite_kind).unwrap().required,
        Some(tech)
    );
    assert_eq!(profiles[0].starting_scout(), kind);
    assert!(!profiles[1].unit_available(elite_kind));
}

#[test]
fn homeland_seats_use_the_named_civilisations_era() {
    let standard = invented(1, "Northlanders", true);
    let mut chronicles = invented(2, "Riverfolk", true);
    chronicles.era = "antiquity".into();
    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![standard, chronicles],
        },
        Default::default(),
    )
    .unwrap();
    assert!(catalog.validate(Some(&[Some(1), Some(2)]), 2).is_err());
    let second = |seats: SeatCivilisations| {
        let shared = seats.shared_out(&[[1.0, 0.0, 0.0]; 2]);
        shared[1].as_ref().unwrap().id()
    };
    assert_eq!(second(catalog.seats(Some(&[Some(2), None]), 2)), 2);
    assert_eq!(second(catalog.seats(Some(&[None, None]), 2)), 1);
}

#[test]
fn age_triggered_native_replacements_use_the_age_unlock_without_a_queue() {
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(2901, "Early ram", 2, None, None));
    civ.tree.push(unit(2902, "Ram", 3, Some(2901), None));
    civ.objects.insert(2901, row(65));
    civ.objects.insert(2902, row(82));
    civ.age_passive[1].push((3, 2901, 2902, -1, 0.0));

    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap();
    let profile = &catalog.civs[&1].1;
    let early = UnitKind::from_imported_land(0).unwrap();
    let ram = UnitKind::from_imported_land(1).unwrap();
    assert_eq!(profile.upgrade_unit(early, Tech::FeudalAge.bit()), early);
    assert_eq!(profile.upgrade_unit(early, Tech::CastleAge.bit()), ram);
}

#[test]
fn companion_rows_keep_castle_training_open_and_gate_the_secondary_site() {
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(2901, "Raider", 3, None, None));
    civ.tree.push(CivilisationTreeNode {
        building: Some(12),
        ..unit(2902, "Raider", 3, None, None)
    });
    civ.tree.push(CivilisationTreeNode {
        kind: TreeKind::Tech,
        ..unit(900, "Open the barracks", 3, None, None)
    });
    civ.objects.insert(2901, row(65));
    civ.objects.insert(2902, row(65));
    civ.research.insert(
        900,
        NativeResearch {
            commands: vec![(2, 2901, 1, 0, 0.0)],
            cost: Default::default(),
            locations: vec![NativeLocation {
                building: 82,
                seconds: 3,
                button: 6,
            }],
            prerequisites: vec![],
            required_count: 0,
        },
    );
    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap();
    let profiles = catalog.chosen(&[1]);
    let profile = &profiles[0];
    let (tech, _) = profile.imported_technologies().next().unwrap();
    let castle = profile
        .imported_unit(UnitKind::from_imported_land(0).unwrap())
        .unwrap();
    let barracks = profile
        .imported_unit(UnitKind::from_imported_land(1).unwrap())
        .unwrap();
    assert_eq!(castle.required, None);
    assert_eq!(castle.training_sites.len(), 1);
    assert_eq!(castle.training_sites[0].building, BuildingKind::Castle);
    assert_eq!(castle.training_sites[0].required, None);
    assert_eq!(barracks.training_sites.len(), 1);
    assert_eq!(barracks.training_sites[0].building, BuildingKind::Barracks);
    assert_eq!(barracks.training_sites[0].required, Some(tech));
}

#[test]
fn compiles_stat_research_for_native_object_ids_and_classes() {
    use aoe_simulation::civilisation::{NativeStatChange as Change, NativeUnitStat as Stat};

    let mut civ = invented(1, "Northlanders", true);
    let bow = 2999;
    let axe = 3010;
    civ.tree.push(unit(bow, "Bog hunter", 3, None, None));
    civ.tree.push(unit(axe, "Raider", 3, None, None));
    civ.objects.insert(bow, row(65));
    civ.objects.insert(
        axe,
        NativeObject {
            unit_class: 6,
            ..row(82)
        },
    );
    for (id, commands) in [
        (
            67,
            vec![(4, -1, 6, 9, 1025.0), (4, axe as i16, -1, 9, -1025.0)],
        ),
        (
            199,
            vec![
                (4, -1, 0, 9, 769.0),
                (4, -1, 0, 1, 1.0),
                (4, -1, 0, 12, 1.0),
                (4, -1, 0, 23, 1.0),
            ],
        ),
        (211, vec![(4, -1, 0, 8, 769.0), (4, -1, 0, 8, 1025.0)]),
        (377, vec![(5, bow as i16, -1, 9, 2956.0)]),
        (435, vec![(4, axe as i16, -1, 0, 20.0)]),
    ] {
        civ.research.insert(
            id,
            NativeResearch {
                cost: Default::default(),
                locations: vec![],
                prerequisites: vec![],
                required_count: 0,
                commands,
            },
        );
    }

    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap();
    let profiles = catalog.chosen(&[1]);
    let effects = |slot| {
        profiles[0]
            .imported_unit(UnitKind::from_imported_land(slot).unwrap())
            .unwrap()
            .stat_effects
            .iter()
            .map(|effect| (effect.tech, effect.stat, effect.change))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        effects(0),
        [
            (Tech::Fletching, Stat::Attack(3), Change::Add(100)),
            (Tech::Fletching, Stat::LineOfSight, Change::Add(100)),
            (Tech::Fletching, Stat::Range, Change::Add(100)),
            (Tech::Fletching, Stat::DisplayedRange, Change::Add(100)),
            (Tech::PaddedArcherArmor, Stat::Armour(3), Change::Add(100)),
            (Tech::PaddedArcherArmor, Stat::Armour(4), Change::Add(100)),
            (
                Tech::SiegeEngineers,
                Stat::Attack(11),
                Change::Multiply(14_000)
            ),
        ],
    );
    assert_eq!(
        effects(1),
        [
            (Tech::Forging, Stat::Attack(4), Change::Add(100)),
            (Tech::Forging, Stat::Attack(4), Change::Add(-100)),
            (Tech::Bloodlines, Stat::HitPoints, Change::Add(2_000)),
        ],
    );
}

#[test]
fn castle_unique_research_carries_its_supported_native_stat_effect() {
    use aoe_simulation::civilisation::{NativeStatChange as Change, NativeUnitStat as Stat};

    let mut civ = invented(1, "Northlanders", true);
    let bow = 2999;
    let technology = 1401;
    civ.tree.push(unit(bow, "Bog hunter", 3, None, None));
    civ.tree.push(CivilisationTreeNode {
        kind: TreeKind::Tech,
        node_type: Some("UniqueTech".into()),
        ..unit(technology, "Deep quivers", 3, None, None)
    });
    civ.objects.insert(bow, row(65));
    civ.research.insert(
        technology,
        NativeResearch {
            commands: vec![(4, -1, 0, 0, 10.0)],
            cost: Stockpile {
                gold: 80,
                ..Default::default()
            },
            locations: vec![NativeLocation {
                building: 82,
                seconds: 45,
                button: 7,
            }],
            prerequisites: vec![102],
            required_count: 1,
        },
    );
    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap();
    let rules = &catalog.chosen(&[1])[0];
    let (tech, research) = rules.imported_technologies().next().unwrap();
    assert_eq!(research.native_id, technology);
    assert_eq!(research.site, BuildingKind::Castle);
    assert_eq!(research.baseline.cost.gold, 80);
    assert_eq!(
        research.baseline.requirement.unwrap().technologies,
        Tech::CastleAge.bit()
    );
    let kind = UnitKind::from_imported_land(0).unwrap();
    let effects = &rules.imported_unit(kind).unwrap().stat_effects;
    assert_eq!(effects.len(), 1);
    assert_eq!(
        (effects[0].tech, effects[0].stat, effects[0].change),
        (tech, Stat::HitPoints, Change::Add(1_000))
    );
}
