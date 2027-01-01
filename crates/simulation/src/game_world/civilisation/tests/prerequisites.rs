use super::*;
use crate::civilisations::{CivilisationPack, TreeKind, bindings, imported::Slots};

fn public() -> CivilisationPack {
    serde_json::from_str(include_str!("../../../civilisations/default.json")).unwrap()
}

fn id(tech: Tech) -> u16 {
    bindings::TECHS.iter().find(|row| row.0 == tech).unwrap().1
}

#[test]
fn advances_require_the_previous_age_even_without_reliable_tree_metadata() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    for (tech, minimum) in [
        (Tech::FeudalAge, Age::Dark),
        (Tech::CastleAge, Age::Feudal),
        (Tech::ImperialAge, Age::Castle),
    ] {
        for age in [None, Some(1), Some(4)] {
            civ.tree
                .iter_mut()
                .find(|n| n.kind == TreeKind::Tech && n.id == id(tech))
                .unwrap()
                .age = age;
            let rules = civ.compiled(&Slots::default()).unwrap();
            assert_eq!(rules.card(tech).unwrap().age, minimum);
            if minimum == Age::Dark {
                continue;
            }
            let owner = PlayerId(0);
            let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
            world.set_civilisation_rules(owner, rules).unwrap();
            world
                .initialize_village(owner, TileCoord::new(32, 32))
                .unwrap();
            let town = world
                .player_buildings(owner)
                .find(|b| b.kind == BuildingKind::TownCenter)
                .unwrap()
                .id;
            assert_eq!(
                world.issue_research(owner, town, tech),
                world.require_age(owner, minimum)
            );
        }
    }
}

#[test]
fn an_excluded_dependent_cannot_keep_a_dead_card_alive() {
    for (from, to) in [
        (Tech::Gillnets, Tech::FishingLines),
        (Tech::FishingLines, Tech::Gillnets),
    ] {
        let mut pack = public();
        let civ = &mut pack.civilisations[0];
        civ.research
            .get_mut(&id(Tech::FishingLines))
            .unwrap()
            .commands
            .clear();
        civ.research.get_mut(&id(from)).unwrap().commands.push((
            102,
            -1,
            -1,
            -1,
            f32::from(id(to)),
        ));
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert!(!rules.tech_available(Tech::FishingLines));
        assert!(!rules.tech_available(Tech::Gillnets));
    }
}

#[test]
fn a_fee_assignment_can_restore_the_default_in_either_code_order() {
    for (first, last) in [
        (Tech::FishingLines, Tech::Gillnets),
        (Tech::Coinage, Tech::Banking),
    ] {
        let mut pack = public();
        let civ = &mut pack.civilisations[0];
        for (tech, rate) in [(first, 0.15), (last, 0.30)] {
            civ.research.get_mut(&id(tech)).unwrap().commands =
                vec![(1, 78, 0, -1, rate), (1, 46, 0, -1, rate)];
        }
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert!(rules.tech_available(last));
        let menu =
            crate::BrowserContent::decode(&crate::browser_content_for(Some(&rules))).unwrap();
        for (bits, rate) in [(first.bit(), 1500), (first.bit() | last.bit(), 3000)] {
            assert_eq!(rules.market_rules(bits).commission_permyriad, rate);
            assert_eq!(menu.market_rules(bits).commission_permyriad, rate);
            assert_eq!(rules.tribute_rate(bits), rate);
        }
    }
}
