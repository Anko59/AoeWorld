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

// Every wanted card is currently available. Name any future exception
// in the private review and pin its key here with the reason.
const WITHOUT_CARD: &[(u64, &str)] = &[];

fn review_key(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325, |key, b| {
        (key ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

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
                        .any(|&(key, why)| key == review_key(&name) && !why.trim().is_empty()),
                    "wanted technology lost without a named reason in the private catalogue audit"
                );
                explained.insert(name);
            }
        }
    }
    assert_eq!(
        explained.len(),
        WITHOUT_CARD.len(),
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
