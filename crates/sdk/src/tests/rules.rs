use crate::{Age, BuildingKind, rules};

#[test]
fn a_missing_upgrade_does_not_remove_the_trainable_base_unit() {
    use crate::{Tech, UnitKind};
    use aoe_simulation::civilisation::CivilisationRules;

    let mut native = CivilisationRules::new(1);
    native.set_unit_available(aoe_simulation::UnitKind::Crossbowman, false);
    native.set_tech_available(aoe_simulation::Tech::Crossbowman, false);
    let civ = rules::Civilisation::from_rules(native);
    let options = civ.training_options(
        BuildingKind::ArcheryRange,
        Age::Castle,
        &[Tech::Crossbowman],
    );
    assert!(options.contains(&UnitKind::Archer));
    assert!(!options.contains(&UnitKind::Crossbowman));
    assert!(
        !civ.technologies()
            .iter()
            .any(|row| row.tech == Tech::Crossbowman)
    );
}

#[test]
fn seated_prices_follow_researched_native_recipes() {
    use crate::{Tech, UnitKind};
    use aoe_core::ResourceKind;
    use aoe_simulation::{
        self as sim,
        civilisation::{CivilisationRules, NativePriceEffect, NativeStatChange, PriceTarget},
    };

    let mut native = CivilisationRules::new(1);
    let price = |resource, change| {
        vec![NativePriceEffect {
            tech: sim::Tech::CastleAge,
            resource,
            change,
        }]
    };
    native.set_price_effects(
        PriceTarget::Unit(sim::UnitKind::Archer),
        price(Some(ResourceKind::Gold), NativeStatChange::Set(2_000)),
    );
    native.set_price_effects(
        PriceTarget::Building(sim::BuildingKind::House),
        price(None, NativeStatChange::Multiply(5_000)),
    );
    let civ = rules::Civilisation::from_rules(native);
    assert_eq!(
        civ.unit_cost(UnitKind::Archer, &[]),
        rules::unit_cost(UnitKind::Archer)
    );
    assert_eq!(civ.unit_cost(UnitKind::Archer, &[Tech::CastleAge]).gold, 20);
    assert_eq!(
        civ.building_cost(BuildingKind::House, &[Tech::CastleAge])
            .wood,
        13
    );
}

#[test]
fn seated_research_prices_use_completed_ages() {
    use crate::Tech;
    use aoe_simulation::civilisation::CivilisationRules;

    let mut native = CivilisationRules::new(1);
    native.set_research_cost_factors([10_000, 9_500, 9_000, 8_500]);
    let civ = rules::Civilisation::from_rules(native);
    assert_eq!(civ.tech_cost(Tech::Loom, &[]), rules::tech_cost(Tech::Loom));
    let researched = [Tech::FeudalAge, Tech::CastleAge];
    assert_eq!(civ.tech_cost(Tech::Loom, &researched).gold, 45);
    assert_eq!(
        civ.tech_cost(Tech::ImperialAge, &researched),
        rules::tech_cost(Tech::ImperialAge)
    );
}

#[test]
fn tournament_imported_class_bonus_matches_native_damage() {
    use aoe_simulation::civilisation::{CivilisationRules, NativeDamage};
    let mut rules = CivilisationRules::new(1);
    let kind = aoe_simulation::UnitKind::from_imported_land(0).unwrap();
    let attack = NativeDamage {
        attacks: vec![(8, 11)],
        ..Default::default()
    };
    let armour = NativeDamage {
        armours: vec![(8, 6)],
        ..Default::default()
    };
    let expected = attack.damage_against(&armour);
    rules.set_unit_damage(kind, attack);
    rules.set_unit_damage(aoe_simulation::UnitKind::Knight, armour);
    let civ = rules::Civilisation::from_rules(rules);
    let imported = crate::UnitKind::CODES[kind as usize];
    assert_eq!(
        civ.unit_counter_bonus(imported, crate::UnitKind::Knight),
        expected
    );
}

#[test]
fn a_civilisations_unit_is_found_by_its_real_name() {
    use aoe_simulation::civilisation::{CivilisationRules, UnitBinding};
    let kind = aoe_simulation::UnitKind::ManAtArms;
    let mut native = CivilisationRules::new(1);
    native.bind_unit(
        kind,
        UnitBinding {
            name: "Bog-hunter".into(),
            native_id: 9002,
            class: 0,
            age: aoe_simulation::Age::Castle,
            counted: None,
            required: None,
            sites: vec![],
            buttons: vec![],
        },
    );
    let civ = rules::Civilisation::from_rules(native);
    let found = civ.unit_named("BogHunter").unwrap();
    assert_eq!(civ.unit(found).unwrap().name, "Bog-hunter");
    assert!(
        civ.units()
            .any(|(kind, row)| kind == found && row.name == "Bog-hunter")
    );
    assert_eq!(civ.unit_named("Nobody"), None);
}

#[test]
fn seat_market_quotes_use_the_same_commission_as_the_game() {
    use aoe_simulation::{
        self as sim,
        civilisations::{CivilisationPack, imported::Slots},
    };
    let mut pack: CivilisationPack = serde_json::from_str(include_str!(
        "../../../simulation/src/civilisations/default.json"
    ))
    .unwrap();
    let civ = &mut pack.civilisations[0];
    civ.research.get_mut(&15).unwrap().commands = vec![(1, 78, 0, -1, 0.07), (1, 46, 0, -1, 0.125)];
    let native = civ.compiled(&Slots::default()).unwrap();
    let market = native.market_rules(sim::Tech::Guilds.bit());
    let seat = rules::Civilisation::from_rules(native);
    assert_eq!(
        rules::tribute_cost(Some(&seat), &[crate::Tech::Guilds], 100),
        113
    );
    assert_eq!(rules::tribute_cost(Some(&seat), &[], 100), 130);
    let quote = |buy| rules::market_quote_for(Some(&seat), &[crate::Tech::Guilds], 100, buy);
    assert_eq!((quote(true), quote(false)), (107, 93));
    assert_eq!(
        (quote(true), quote(false)),
        (market.buy_cost(100), market.sell_proceeds(100))
    );
    assert_eq!(rules::market_quote_for(Some(&seat), &[], 100, true), 130);
    let public =
        sim::civilisation::CivilisationRules::public().market_rules(sim::Tech::Guilds.bit());
    assert_eq!(
        rules::market_quote_for(None, &[crate::Tech::Guilds], 100, true),
        public.buy_cost(100)
    );
}

#[test]
fn shared_successors_are_listed_by_both_research_choices() {
    use aoe_simulation::{
        Tech as T, UnitKind as U,
        civilisation::{CivilisationRules, ResearchPrerequisites, TriggeredUpgrade, UnitUpgrade},
    };
    let mut native = CivilisationRules::new(1);
    native.exclude_pair(T::Crossbowman, T::EliteSkirmisher);
    native.add_triggered_upgrade(TriggeredUpgrade {
        requirement: ResearchPrerequisites {
            technologies: T::EliteSkirmisher.bit(),
            required: 1,
        },
        upgrade: UnitUpgrade {
            from: U::Skirmisher,
            to: U::Crossbowman,
        },
    });
    let civ = rules::Civilisation::from_rules(native);
    for tech in [crate::Tech::Crossbowman, crate::Tech::EliteSkirmisher] {
        let card = civ
            .technologies()
            .iter()
            .find(|row| row.tech == tech)
            .unwrap();
        assert!(card.unlocks.contains(&crate::UnitKind::Crossbowman));
    }
}

#[test]
fn imported_research_reports_an_imported_prerequisite() {
    use aoe_simulation::civilisations::{CivilisationPack, imported::Slots};
    let mut pack: CivilisationPack = serde_json::from_str(include_str!(
        "../../../simulation/src/civilisations/default.json"
    ))
    .unwrap();
    let civ = &mut pack.civilisations[0];
    for (old, new) in [(906, 3000), (65, 3001)] {
        let mut node = civ
            .tree
            .iter()
            .find(|node| {
                node.id == old && node.kind == aoe_simulation::civilisations::TreeKind::Tech
            })
            .unwrap()
            .clone();
        node.id = new;
        civ.tree.push(node);
        let mut row = civ.research[&old].clone();
        if new == 3001 {
            row.prerequisites = vec![3000];
        }
        civ.research.insert(new, row);
    }
    let seat = rules::Civilisation::from_rules(civ.compiled(&Slots::default()).unwrap());
    let card = seat
        .technologies()
        .iter()
        .find(|card| card.tech == crate::Tech::Imported001)
        .unwrap();
    assert_eq!(card.prerequisite, Some(crate::Tech::Imported000));
}

#[test]
fn counted_promotion_is_attributed_to_each_required_card() {
    use aoe_simulation::{
        Tech as T, UnitKind as U,
        civilisation::{CivilisationRules, ResearchPrerequisites, TriggeredUpgrade, UnitUpgrade},
    };
    let mut native = CivilisationRules::new(1);
    native.add_triggered_upgrade(TriggeredUpgrade {
        requirement: ResearchPrerequisites {
            technologies: T::Loom.bit() | T::TownWatch.bit(),
            required: 2,
        },
        upgrade: UnitUpgrade {
            from: U::Archer,
            to: U::Skirmisher,
        },
    });
    let civ = rules::Civilisation::from_rules(native);
    for tech in [crate::Tech::Loom, crate::Tech::TownWatch] {
        assert!(
            civ.technologies()
                .iter()
                .find(|r| r.tech == tech)
                .unwrap()
                .upgrades
                .contains(&crate::UnitKind::Archer)
        );
    }
}
