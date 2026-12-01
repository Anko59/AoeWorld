use super::*;
use aoe_simulation::UnitKind;

#[test]
fn native_passive_effects_change_recipe_cost_live_attack_hp_and_research_availability() {
    let mut civ = invented(8, "Riverfolk", true);
    civ.tree.push(CivilisationTreeNode {
        id: 448,
        name: "Scout".into(),
        kind: TreeKind::Unit,
        available: true,
        age: None,
        building: None,
        link: None,
        link_kind: None,
        trigger_tech: None,
        node_type: None,
    });
    civ.objects.insert(
        448,
        NativeObject {
            unit_class: 12,
            hp: 40,
            los_hundredths: 600,
            footprint_hundredths: [50; 2],
            garrison: 0,
            housing: 0,
            enabled: true,
            death_millis: None,
            speed_hundredths: Some(134),
            cost: Stockpile {
                food: 80,
                ..Stockpile::default()
            },
            locations: vec![NativeLocation {
                building: 101,
                seconds: 30,
                button: 1,
            }],
            required_tech: None,
            combat: Some(NativeCombat {
                base_armour: 0,
                attacks: vec![(4, 3)],
                armours: vec![],
                reload_centiseconds: 200,
                range_hundredths: 0,
                min_range_hundredths: 0,
                projectile: None,
                windup_millis: None,
            }),
        },
    );
    civ.passive = vec![
        (5, 448, -1, 0, 1.25),
        (4, -1, 12, 9, 1026.0),
        (5, 448, -1, 103, 0.5),
        (1, 1, 1, -1, 50.0),
        (102, -1, -1, -1, 22.0),
    ];
    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "b".repeat(64),
            civilisations: vec![civ],
        },
        std::path::PathBuf::new(),
    )
    .unwrap();
    let rules = &catalog.civs[&8].1;
    let browser = BrowserContent::decode(&browser_content_for(Some(rules))).unwrap();
    let scout = &browser.units[UnitKind::Scout as usize].combat;
    assert_eq!(scout.hp, 50);
    assert_eq!(scout.attack, 5);
    assert_eq!(scout.training.unwrap().cost.food, 40);
    assert_eq!(
        rules.unit_damage(UnitKind::Scout).unwrap().attacks,
        [(4, 5)]
    );
    assert!(!rules.tech_available(Tech::Loom));
    assert!(!browser.techs[Tech::Loom as usize].available);
}
