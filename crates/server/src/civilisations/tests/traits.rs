//! DAT unit traits: regeneration (109), combat ability (63), damage
//! reflection (118) and bonus damage resistance (24), from research and from
//! match-start bonuses; and the unique technologies of the real catalogue
//! that still have no research card.
use super::{
    imported::{row, unit},
    *,
};

use std::path::PathBuf;

mod dropped;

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
fn a_regeneration_technology_gets_a_card_and_its_effect() {
    use aoe_simulation::civilisation::{NativeStatChange, NativeUnitStat};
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

/// Unique technologies of the real catalogue that need a mechanic the
/// game does not have yet, by DE name, with the reason.
const WITHOUT_CARD: &[(&str, &str)] = &[
    (
        "Saracens: Bimaristan",
        "engine flag 7: Monks heal several units",
    ),
    (
        "Mongols: Nomads",
        "House replacement keeps population (op 3)",
    ),
    (
        "Huns: Atheism",
        "engine flag 56: victory timers and Spies price",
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
    (
        "Vietnamese: Paper Money",
        "engine flag 15: lumber income in gold",
    ),
    (
        "Cumans: Cuman Mercenaries",
        "engine flag 53: free allied Kipchaks",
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
    ("Georgians: Aznauri Cavalry", "fractional population (110)"),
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
        "Athenians: Delian League",
        "aura flag on unbound Chronicles units",
    ),
    (
        "Athenians: Economic Policy",
        "repeatable policy and spawn (op 7)",
    ),
    (
        "Spartans: Agoge",
        "engine flags 522 and 523: proximity bonus",
    ),
    ("Spartans: Ephorate", "upgrades of unbound Chronicles units"),
    (
        "Spartans: Morai",
        "unbound Chronicles units; flags 527, 528",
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
// The private review names the remaining cards by seat and technology.
// Pin the exact UTF-8 keys without copying new catalogue names into Git.
fn review_key(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325, |key, b| {
        (key ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

const ADDITIONAL_REASONS: &[(u64, &str)] = &[
    (
        0x0b2b227298c29762,
        "Projectile changes need unavailable actors and class accuracy alone has no supported target",
    ),
    (
        0x0827cae784d3da9c,
        "No trainable actor for the reload and work-rate commands",
    ),
];

#[test]
fn every_wanted_unique_or_regional_technology_has_a_card_or_a_named_reason() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../local-assets/civilisations.json");
    if !path.is_file() {
        eprintln!("local civilisation catalogue not present: skipped");
        return;
    }
    let catalogue = Catalog::load(&path).unwrap();
    let mut seen = Vec::new();
    let mut explained = std::collections::BTreeSet::new();
    for (civ, rules) in catalogue.civs.values() {
        for node in civ.tree.iter().filter(|node| {
            node.available
                && node.kind == TreeKind::Tech
                && matches!(
                    node.node_type.as_deref(),
                    Some("UniqueTech" | "RegionalTech")
                )
        }) {
            let name = format!("{}: {}", civ.name, node.name);
            seen.push(name.clone());
            if !rules
                .imported_technologies()
                .any(|(tech, row)| row.native_id == node.id && rules.tech_available(tech))
            {
                assert!(
                    WITHOUT_CARD
                        .iter()
                        .any(|&(listed, why)| listed == name && !why.trim().is_empty())
                        || ADDITIONAL_REASONS
                            .iter()
                            .any(|&(key, why)| key == review_key(&name) && !why.trim().is_empty()),
                    "wanted technology lost without a named reason in the private catalogue audit"
                );
                explained.insert(name);
            }
        }
    }
    assert_eq!(
        explained.len(),
        WITHOUT_CARD.len() + ADDITIONAL_REASONS.len(),
        "retire obsolete reasons for cards now offered"
    );

    seen.sort();
    seen.dedup();
    assert_eq!(
        review_key(&seen.join("\n")),
        0x8e6322d51a982491,
        "review changes to the wanted research tree, including removed nodes"
    );
}
