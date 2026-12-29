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
