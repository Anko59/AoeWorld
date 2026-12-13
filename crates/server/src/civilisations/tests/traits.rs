//! DAT unit traits: regeneration (109), combat ability (63), damage
//! reflection (118) and bonus damage resistance (24), from research and from
//! match-start bonuses; and the unique technologies of the real catalogue
//! that still have no research card.
use super::{
    imported::{row, unit},
    *,
};
use crate::civilisations::imported::effects::attribute_change;
use aoe_simulation::civilisation::{NativeStatChange, NativeUnitStat};
use std::path::PathBuf;

const CAMEL: u16 = 2999;
const MAGHREBI: u16 = 579;

fn catalogue(commands: Vec<NativeEffectCommand>, passive: Vec<NativeEffectCommand>) -> Catalog {
    let mut civ = invented(1, "Northlanders", true);
    civ.objects.insert(CAMEL, row(30));
    civ.tree.push(unit(CAMEL, "Camel", 3, None, None));
    civ.tree.push(CivilisationTreeNode {
        id: MAGHREBI,
        kind: TreeKind::Tech,
        node_type: Some("UniqueTech".into()),
        ..unit(MAGHREBI, "Maghrebi Camels", 3, None, None)
    });
    civ.research.insert(
        MAGHREBI,
        NativeResearch {
            commands,
            cost: Stockpile::default(),
            locations: vec![NativeLocation {
                building: 82,
                seconds: 1,
                button: 6,
            }],
            prerequisites: vec![102],
            required_count: 1,
        },
    );
    civ.passive = passive;
    Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap()
}

#[test]
fn trait_attributes_map_to_their_stats_in_hundredths() {
    let change = |op, attribute, value| attribute_change(CAMEL, 0, (op, -1, 0, attribute, value));
    assert_eq!(
        change(4, 109, 15.0),
        Some((NativeUnitStat::Regeneration, NativeStatChange::Add(1_500)))
    );
    assert_eq!(
        change(4, 63, 1.0),
        Some((NativeUnitStat::CombatAbility, NativeStatChange::Add(100)))
    );
    assert_eq!(
        change(4, 118, 0.25),
        Some((NativeUnitStat::DamageReflection, NativeStatChange::Add(25)))
    );
    assert_eq!(
        change(0, 24, 0.33),
        Some((NativeUnitStat::BonusResistance, NativeStatChange::Set(33)))
    );
}

#[test]
fn a_regeneration_technology_gets_a_card_and_its_effect() {
    let catalogue = catalogue(vec![(4, CAMEL as i16, -1, 109, 15.0)], Vec::new());
    let rules = &catalogue.civs[&1].1;
    let (tech, _) = rules
        .imported_technologies()
        .find(|(_, row)| row.native_id == MAGHREBI)
        .expect("Maghrebi Camels is offered");
    let camel = rules.imported_units().next().unwrap();
    assert!(camel.stat_effects.iter().any(|effect| effect.tech == tech
        && effect.stat == NativeUnitStat::Regeneration
        && effect.change == NativeStatChange::Add(1_500)));
}

#[test]
fn match_start_trait_commands_set_the_unit_traits() {
    let catalogue = catalogue(
        Vec::new(),
        vec![
            (0, CAMEL as i16, -1, 24, 0.33),
            (4, -1, 0, 109, 20.0),
            (4, CAMEL as i16, -1, 63, 1.0),
            (4, CAMEL as i16, -1, 118, 0.1),
        ],
    );
    let rules = &catalogue.civs[&1].1;
    let kind = rules.imported_units().next().unwrap().combat.kind;
    let traits = rules.unit_traits(kind);
    assert_eq!(traits.bonus_resistance, 33);
    assert_eq!(traits.regeneration, 2_000);
    assert_eq!(traits.ability, 100);
    assert_eq!(traits.reflection, 10);
}

/// The Persian team bonus: Knights (38) +2 attack against archers (class 15).
#[test]
fn team_attack_commands_become_team_unit_stats() {
    let mut civ = invented(1, "Northlanders", true);
    civ.team = vec![(4, 38, -1, 9, 3842.0), (4, 38, -1, 1, 2.0)];
    let catalogue = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap();
    let rules = &catalogue.civs[&1].1;
    assert_eq!(
        rules.team_unit_stats(aoe_simulation::UnitKind::Knight),
        [(NativeUnitStat::Attack(15), NativeStatChange::Add(200))]
    );
}

/// Unique technologies of the real catalogue that need a mechanic the
/// game does not have yet, by DE name, with the reason.
const WITHOUT_CARD: &[(&str, &str)] = &[
    (
        "Teutons: Crenellations",
        "Castle range and garrisoned infantry fire (130)",
    ),
    (
        "Japanese: Kataparuto",
        "Trebuchet pack speed; unpacked reload not bound",
    ),
    (
        "Persians: Citadels",
        "Castle attack classes and structure substitution",
    ),
    (
        "Saracens: Bimaristan",
        "engine flag 7: Monks heal several units",
    ),
    (
        "Mongols: Nomads",
        "House replacement keeps population (op 3)",
    ),
    (
        "Celts: Stronghold",
        "Castle reload and engine flag 8 healing aura",
    ),
    (
        "Huns: Atheism",
        "engine flag 56: victory timers and Spies price",
    ),
    (
        "Koreans: Eupseong",
        "tower range: no structure range effect",
    ),
    (
        "Italians: Pirotechnia",
        "projectile pass-through (67, 68, 119)",
    ),
    (
        "Hindustanis: Grand Trunk Road",
        "trade and Market fee resources",
    ),
    (
        "Portuguese: Arquebus",
        "smart projectiles (19) and projectile speed",
    ),
    (
        "Berbers: Kasbah",
        "engine flag 52 and allied Castle work rate",
    ),
    ("Malay: Thalassocracy", "Dock replacement by Harbor (op 3)"),
    (
        "Vietnamese: Paper Money",
        "engine flag 15: lumber income in gold",
    ),
    (
        "Cumans: Cuman Mercenaries",
        "engine flag 53: free allied Kipchaks",
    ),
    (
        "Lithuanians: Hill Forts",
        "Town Center range: no structure range effect",
    ),
    (
        "Burgundians: Burgundian Vineyards",
        "engine flag 14: farm gold",
    ),
    (
        "Burgundians: Flemish Revolution",
        "engine flag 55: villager transformation",
    ),
    (
        "Sicilians: First Crusade",
        "engine flag 54: Serjeant spawn per Town Center",
    ),
    ("Bengalis: Mahayana", "fractional population (110)"),
    (
        "Georgians: Svan Towers",
        "tower attack and pass-through on structures",
    ),
    ("Georgians: Aznauri Cavalry", "fractional population (110)"),
    (
        "Achaemenids: Scythed Chariots",
        "exclusive choice; Chronicles units unbound",
    ),
    (
        "Achaemenids: Economic Town Center",
        "exclusive Town Center replacement (op 3)",
    ),
    (
        "Achaemenids: Military Town Center",
        "exclusive Town Center replacement (op 3)",
    ),
    (
        "Achaemenids: Defensive Town Center",
        "exclusive Town Center replacement (op 3)",
    ),
    ("Athenians: Taxiarchs", "engine flags 525 and 526: aura"),
    (
        "Athenians: Eisphora",
        "exclusive choice; Chronicles units unbound",
    ),
    (
        "Athenians: Trierarchies",
        "charge (59-62) on unbound Chronicles navy",
    ),
    (
        "Athenians: Delian League",
        "aura flag on unbound Chronicles units",
    ),
    (
        "Athenians: Economic Policy",
        "repeatable policy and spawn (op 7)",
    ),
    (
        "Athenians: Naval Policy",
        "repeatable policy and spawn (op 7)",
    ),
    (
        "Athenians: Military Policy",
        "repeatable policy and spawn (op 7)",
    ),
    (
        "Spartans: Helot Levies",
        "exclusive choice (op 102) bars the card gate",
    ),
    (
        "Spartans: Agoge",
        "engine flags 522 and 523: proximity bonus",
    ),
    (
        "Spartans: Xyphos",
        "ability flags on unbound Chronicles navy",
    ),
    (
        "Spartans: Peloponnesian League",
        "Fort gold flag; Chronicles navy unbound",
    ),
    ("Shu: Coiled Serpent Array", "engine flag 6: proximity HP"),
    (
        "Wu: Red Cliffs Tactics",
        "engine flag 10 and fire projectiles",
    ),
    ("Wei: Tuntian", "engine flag 4: military food"),
    (
        "Khitans: Ordo Cavalry",
        "engine flag 3: regeneration after a kill",
    ),
    ("Macedonians: Veteran Chiliarchs", "tech modifiers (op 8)"),
    (
        "Macedonians: Pezhetairoi",
        "minimum range on unbound Chronicles units",
    ),
    ("Macedonians: Ends of the World", "engine flag 560: aura"),
    ("Macedonians: Sarissophoroi", "charge (59-62, 81)"),
    (
        "Thracians: Odomantian Raiders",
        "engine flag 1000: kill gold",
    ),
    (
        "Thracians: Bessian Metalworking",
        "ability flag 4: armour damage",
    ),
    (
        "Thracians: Dii Plunderers",
        "engine flag 1003: attack income",
    ),
    ("Thracians: Peltasts", "projectile pass-through (67-69)"),
    ("Puru: Vadhāvadha", "blast on unbound Chronicles units"),
    (
        "Puru: Vedic Teachings",
        "hard-coded effect; only exclusive-choice commands",
    ),
    (
        "Puru: Leaf-Headed Shafts",
        "engine flags 561 and 562: distance damage",
    ),
    (
        "Puru: Skandhavaras",
        "hard-coded effect; only exclusive-choice commands",
    ),
    ("Mapuche: Malon", "projectile pass-through (67, 68)"),
    (
        "Mapuche: Butalmapu",
        "engine flag 51 and allied unit prices",
    ),
    ("Tupi: Curare", "engine flag 25 and poison trail (145-147)"),
    ("Saxons: Shield Wall", "engine flag 31: proximity armour"),
    (
        "Varangians: Gothikon",
        "charge (59-62) and secondary projectile (125)",
    ),
    ("Danes: Hamask", "engine flag 30: health-dependent damage"),
];

/// Every available unique technology of the local DE catalogue has a
/// research card, except the reasoned list above. Skipped without the
/// local catalogue, as in CI.
#[test]
fn every_real_unique_technology_has_a_card_or_a_reason() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/civilisations.json");
    if !path.is_file() {
        eprintln!("local civilisation catalogue not present: skipped");
        return;
    }
    let catalogue = Catalog::load(&path).unwrap();
    let mut missing = Vec::new();
    for (civ, rules) in catalogue.civs.values() {
        for node in civ.tree.iter().filter(|node| {
            node.available
                && node.kind == TreeKind::Tech
                && node.node_type.as_deref() == Some("UniqueTech")
        }) {
            if !rules
                .imported_technologies()
                .any(|(_, row)| row.native_id == node.id)
            {
                missing.push(format!("{}: {}", civ.name, node.name));
            }
        }
    }
    let expected: Vec<_> = WITHOUT_CARD.iter().map(|(name, _)| *name).collect();
    assert_eq!(missing, expected, "unique technologies without a card");
}
