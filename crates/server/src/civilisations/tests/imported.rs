use super::*;
use aoe_simulation::{Age, DamageKind, UnitKind};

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
    super::roster_import::advance(&mut a, 103);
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

    let catalog = catalog_for(vec![b, a]);
    let profiles = catalog.chosen(&[1, 2]);
    let kind = UnitKind::from_imported_land(1).unwrap();
    let elite_kind = UnitKind::from_imported_land(2).unwrap();
    let native = profiles[0].imported_unit(kind).unwrap();
    assert_eq!(native.native_id, base);
    assert_eq!(native.age, Age::Castle);
    assert_eq!(native.combat.attack_kind, DamageKind::Melee);
    assert_eq!(native.projectile.unwrap().id, 2048);
    assert_eq!(
        profiles[0].unit_timing(kind).unwrap().windup_millis,
        Some(380)
    );
    assert_eq!(native.training_sites[1].seconds, 21);
    assert_eq!(
        profiles[0].unit_damage(kind).unwrap().attacks,
        [(4, 8), (8, 4)]
    );
    assert_eq!(profiles[1].imported_unit(kind).unwrap().combat.hp, 70);
    let (tech, research) = profiles[0]
        .imported_technologies()
        .find(|(_, r)| r.native_id == upgrade)
        .unwrap();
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
fn age_triggered_native_replacements_use_the_age_unlock_without_a_queue() {
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(2901, "Early ram", 2, None, None));
    civ.tree.push(unit(2902, "Ram", 3, Some(2901), None));
    civ.objects.insert(2901, row(65));
    civ.objects.insert(2902, row(82));
    super::roster_import::advance(&mut civ, 102);
    civ.age_passive[1].push((3, 2901, 2902, -1, 0.0));

    let catalog = catalog_for(vec![civ]);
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
    let mut choice = civ.clone();
    choice.tree.push(CivilisationTreeNode {
        kind: TreeKind::Tech,
        ..unit(901, "Second unlock", 3, None, None)
    });
    choice.research.insert(901, choice.research[&900].clone());
    choice.objects.get_mut(&2901).unwrap().enabled = false;
    choice.objects.get_mut(&2902).unwrap().enabled = false;
    let profiles = catalog_for(vec![choice]).chosen(&[1]);
    let rules = &profiles[0];
    let menu = aoe_simulation::civilisation::Catalogue(Some(rules));
    let primary = menu.unit(UnitKind::from_imported_land(0).unwrap()).unwrap();
    let secondary = menu.unit(UnitKind::from_imported_land(1).unwrap()).unwrap();
    assert!(primary.unlocked(primary.sites[0], 0));
    assert!(!secondary.unlocked(secondary.sites[0], 0));
    assert_eq!(rules.imported_technologies().count(), 2);
    for (tech, _) in rules.imported_technologies() {
        assert!(secondary.unlocked(secondary.sites[0], tech.bit()));
    }

    let catalog = catalog_for(vec![civ]);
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
fn a_civilisation_without_a_farm_in_its_tree_may_still_farm() {
    let catalog = catalog_for(vec![invented(1, "Northlanders", true)]);
    assert!(catalog.chosen(&[1])[0].building_available(BuildingKind::Farm));
}

#[test]
fn projectile_selectors_grant_ballistics_to_their_firing_units() {
    use aoe_simulation::civilisations::{CivilisationPack, imported::Slots};
    let mut pack: CivilisationPack = serde_json::from_str(include_str!(
        "../../../../simulation/src/civilisations/default.json"
    ))
    .unwrap();
    let civ = &mut pack.civilisations[0];
    let archer = civ.objects.get_mut(&4).unwrap();
    archer.combat = row(40).combat;
    let projectile = archer.combat.as_ref().unwrap().projectile.unwrap();
    let tech = bindings::TECHS
        .iter()
        .find(|entry| entry.0 == Tech::Ballistics)
        .unwrap()
        .1;
    civ.research.get_mut(&tech).unwrap().commands = vec![(0, projectile.id as i16, -1, 19, 1.)];
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(rules.tech_available(Tech::Ballistics));
}
