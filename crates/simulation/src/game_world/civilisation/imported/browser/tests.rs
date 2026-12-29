use super::*;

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
