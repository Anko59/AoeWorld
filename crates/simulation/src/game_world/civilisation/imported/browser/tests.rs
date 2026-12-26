use super::*;

#[test]
fn browser_roster_accepts_only_complete_sorted_seat_bindings() {
    let content = NativeBrowserContent {
        owner: 1,
        seats: vec![(PlayerId(0), 1)],
        civilisations: vec![(
            1,
            NativeBrowserSeat {
                units: vec![],
                buildings: vec![],
                research: vec![],
                replacements: vec![],
                building_upgrades: vec![],
                prices: NativePrices::default(),
                price_technologies: 0,
            },
        )],
        buttons: vec![(Tech::Loom, 6)],
    };
    let bytes = content.encode();
    let decoded = NativeBrowserContent::decode(&bytes).unwrap();
    assert_eq!(decoded.research_button(Tech::Loom as u8), 6);
    assert_eq!(decoded.research_button(Tech::TownWatch as u8), 0);
    assert!(decoded.owner().is_some());
    assert!(decoded.player(PlayerId(0)).is_some());
    assert!(NativeBrowserContent::decode(&bytes[..bytes.len() - 1]).is_err());
    assert!(NativeBrowserContent::decode(&[bytes, vec![0]].concat()).is_err());
    let invalid = NativeBrowserContent {
        seats: vec![(PlayerId(2), 1), (PlayerId(0), 1)],
        ..content
    };
    assert!(NativeBrowserContent::decode(&invalid.encode()).is_err());
}

#[test]
fn the_archer_card_applies_range_once_even_with_a_display_range_effect() {
    let own = PlayerId(0);
    let kind = UnitKind::Archer;
    let researched = Tech::CastleAge;
    let mut rules = CivilisationRules::new(1);
    let mut weapon = *crate::unit_combat(kind);
    weapon.range = 5;
    rules.set_unit(weapon);
    rules.set_stock_unit_effects(
        kind,
        vec![
            NativeUnitEffect {
                tech: researched,
                stat: NativeUnitStat::Range,
                change: NativeStatChange::Add(100),
            },
            NativeUnitEffect {
                tech: researched,
                stat: NativeUnitStat::DisplayedRange,
                change: NativeStatChange::Add(100),
            },
            NativeUnitEffect {
                tech: researched,
                stat: NativeUnitStat::Armour(3),
                change: NativeStatChange::Add(200),
            },
        ],
    );
    let mut world = crate::GameWorld::new(Default::default()).unwrap();
    world.set_civilisation_rules(own, rules).unwrap();
    let data = world.native_browser_content(own).unwrap().encode();
    let seat = NativeBrowserContent::decode(&data).unwrap();
    assert_eq!(seat.unit_combat(own, kind, 0), Some(weapon));
    let upgraded = seat.unit_combat(own, kind, researched.bit()).unwrap();
    assert_eq!(upgraded.range, 6);
    assert_eq!(upgraded.pierce_armour, weapon.pierce_armour + 2);
}

#[test]
fn the_browser_rejects_a_cycle_in_a_seats_building_replacements() {
    let owner = PlayerId(0);
    let mut world = crate::GameWorld::new(Default::default()).unwrap();
    world
        .set_civilisation_rules(owner, CivilisationRules::new(1))
        .unwrap();
    let mut roster = world.native_browser_content(owner).unwrap();
    let [a, b, c] = [BuildingKind::Mill, BuildingKind::Market, BuildingKind::Dock];
    for (from, to) in [(a, b), (b, c), (c, a)] {
        assert!(NativeBrowserContent::decode(&roster.encode()).is_ok());
        roster.civilisations[0]
            .1
            .building_upgrades
            .push(crate::civilisation::BuildingUpgrade {
                from,
                to,
                tech: Tech::CastleAge,
            });
    }
    assert!(NativeBrowserContent::decode(&roster.encode()).is_err());
}

#[test]
fn an_upgrade_cannot_loop_back_through_a_public_rank() {
    let owner = PlayerId(0);
    let mut profile = CivilisationRules::new(1);
    let mut world = crate::GameWorld::new(Default::default()).unwrap();
    world
        .set_civilisation_rules(owner, profile.clone())
        .unwrap();
    let mut roster = world.native_browser_content(owner).unwrap();
    let reverse = TriggeredUpgrade {
        upgrade: UnitUpgrade {
            from: UnitKind::EliteSkirmisher,
            to: UnitKind::Skirmisher,
        },
        requirement: ResearchPrerequisites {
            technologies: Tech::CastleAge.bit(),
            required: 1,
        },
    };
    profile.add_triggered_upgrade(reverse);
    assert!(profile.validate().is_err());
    roster.civilisations[0].1.replacements.push(reverse);
    assert!(NativeBrowserContent::decode(&roster.encode()).is_err());
}
