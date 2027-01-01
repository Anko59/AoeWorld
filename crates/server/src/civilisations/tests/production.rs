use super::{
    imported::{row, unit},
    *,
};
use aoe_simulation::UnitKind;

#[test]
fn creation_time_effect_changes_the_live_production_queue() {
    use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};
    let mut civ = invented(1, "Northlanders", true);
    let mut villager = row(25);
    villager.locations = vec![NativeLocation {
        building: 109,
        seconds: 25,
        button: 1,
    }];
    villager.cost.gold = 0;
    civ.tree.push(unit(83, "Villager", 1, None, None));
    civ.objects.insert(83, villager);
    civ.passive = vec![(0, 83, -1, 101, 2.0)];
    let catalog = catalog_for(vec![civ]);
    let player = PlayerId(0);
    let config = WorldConfig::new(64, 64, Seed(1)).unwrap();
    let mut world = aoe_simulation::GameWorld::new(config).unwrap();
    world
        .set_civilisation_rules(player, catalog.civs[&1].1.clone())
        .unwrap();
    world
        .initialize_village(player, TileCoord::new(20, 20))
        .unwrap();
    let center = world
        .buildings()
        .find(|building| building.player == player && building.kind == BuildingKind::TownCenter)
        .unwrap()
        .id;
    world
        .issue_train(player, center, UnitKind::Villager)
        .unwrap();
    let building = world.building(center).unwrap();
    assert_eq!(
        building.production_queue[0].total_ticks,
        2 * u64::from(config.tick_hz)
    );
}

mod catalogue;

fn check_rank_card(
    bot: &aoe_sdk::rules::Civilisation,
    trigger: Tech,
    code: aoe_sdk::UnitKind,
    line: Option<aoe_sdk::UnitKind>,
    label: &str,
) {
    let card = bot
        .technologies()
        .iter()
        .find(|card| card.tech as u8 == trigger as u8)
        .unwrap_or_else(|| panic!("no SDK research for {label}"));
    assert!(
        card.unlocks.contains(&code),
        "SDK unlock missing for {label}"
    );
    let Some(line) = line else { return };
    assert!(
        card.upgrades.contains(&line),
        "SDK upgrade missing for {label}"
    );
    assert_eq!(
        card.upgrades.iter().filter(|&&kind| kind == line).count(),
        1,
        "duplicate SDK line for {label}"
    );
}

fn check_catalogue(
    rules: &aoe_simulation::civilisation::CivilisationRules,
    menu: &BrowserContent,
    native: &aoe_simulation::civilisation::NativeBrowserContent,
    bot: &aoe_sdk::rules::Civilisation,
) {
    use aoe_simulation::civilisation::Catalogue;
    let catalogue = Catalogue(Some(rules));
    for row in catalogue
        .technologies()
        .filter(|row| rules.tech_available(row.tech))
    {
        let code = row.tech as u8;
        let card = menu.techs.iter().find(|t| t.tech == code).unwrap();
        assert!(card.available);
        assert_eq!(
            (card.building, card.cost, card.seconds),
            (row.building as u8, row.cost, row.seconds)
        );
        let plan = bot
            .technologies()
            .iter()
            .find(|t| t.tech as u8 == code)
            .unwrap();
        assert_eq!(
            (plan.building as u8, plan.seconds),
            (card.building, card.seconds)
        );
        let cost = bot.tech_cost(plan.tech, &[]);
        let expected = rules.prices().research_price(row.tech, 0, row.cost);
        assert_eq!(
            (cost.food, cost.wood, cost.gold, cost.stone),
            (expected.food, expected.wood, expected.gold, expected.stone)
        );
    }
    for row in catalogue.buildings() {
        let actor = native.building_actor(aoe_core::PlayerId(0), row.kind);
        assert_eq!(
            actor,
            if row.kind.identity().is_some() {
                None
            } else {
                row.portrait
            }
        );
    }
}
