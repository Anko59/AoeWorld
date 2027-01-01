use super::super::army::{menu, quote};
use super::*;

fn player() -> GameplayPlayerState {
    GameplayPlayerState {
        reserve: Default::default(),
        player: PlayerId(0),
        stockpile: Stockpile {
            food: 10_000,
            gold: 10_000,
            ..Default::default()
        },
        population_used: 4,
        population_cap: 100,
        age: Age::Dark,
        researched: 0,
        market_prices: Default::default(),
        recent_deliveries: [0; 4],
        unit_counts: [0; aoe_protocol::UnitKind::COUNT],
        held_tiles: 0,
        held_share_ppm: 0,
        food_upkeep_per_minute: 0,
        food_upkeep_shortage: false,
        wood_upkeep_per_minute: 0,
        wood_upkeep_shortage: false,
        field_heroes: Vec::new(),
        blocked_research: 0,
        research_discounts: Vec::new(),
        spies: Default::default(),
    }
}

#[wasm_bindgen_test]
fn an_army_is_priced_and_its_food_counted_before_the_order() {
    let militia = UnitKind::Militia;
    let price = availability::training_cost(militia, 0).unwrap();
    let mut player = player();
    let men = quote(&player, 100, &[militia as u32, 1]);
    assert_eq!(men[0], f64::from(price.food) * 100.0);
    assert_eq!(men[2], f64::from(price.gold) * 100.0);
    let bill = f64::from(militia.food_upkeep_weight()) * 100.0;
    assert_eq!(men[4], bill);
    assert_eq!(men[5], (10_000.0 - men[0]) / bill);
    assert_eq!(men[6..], [f64::from(militia as u16), 100.0]);

    // The men who eat already eat from the same stock.
    player.food_upkeep_per_minute = 100;
    let more = quote(&player, 100, &[militia as u32, 1]);
    assert_eq!(more[5], (10_000.0 - men[0]) / (bill + 100.0));
}

#[wasm_bindgen_test]
fn a_kept_mix_follows_the_upgrades_of_its_kinds() {
    let mut player = player();
    player.researched = aoe_simulation::Tech::ManAtArms.bit();
    let parts = [UnitKind::Militia as u32, 2, UnitKind::ManAtArms as u32, 1];
    let men = quote(&player, 30, &parts);
    let now = f64::from(UnitKind::ManAtArms as u16);
    assert_eq!(men[6..], [now, 30.0, now, 0.0]);
}

/// The page keeps the kinds of the last match; the next one starts without
/// its upgrades.
#[wasm_bindgen_test]
fn a_mix_kept_from_an_upgraded_army_starts_over_in_a_new_match() {
    let row = |kind: UnitKind| [f64::from(kind as u16), 30.0];
    for (kept, first) in [
        (UnitKind::ManAtArms, UnitKind::Militia),
        (UnitKind::Champion, UnitKind::Militia),
        (UnitKind::Halberdier, UnitKind::Spearman),
        (UnitKind::Paladin, UnitKind::Knight),
        (UnitKind::Hussar, UnitKind::Scout),
        (UnitKind::Monk, UnitKind::Monk),
    ] {
        let men = quote(&player(), 30, &[kept as u32, 1]);
        assert_eq!(men[6..], row(first), "{kept:?}");
    }
}

#[wasm_bindgen_test]
fn the_menu_groups_units_by_class_and_keeps_every_one() {
    let units = [
        (UnitKind::Villager, 1),
        (UnitKind::Knight, 7),
        (UnitKind::Militia, 1),
        (UnitKind::Scout, 1),
        (UnitKind::Spearman, 6),
    ];
    let (labels, rows) = menu(&units);
    assert_eq!(labels, ["Infantry", "Cavalry", "Villagers"]);
    let row = |kind: UnitKind, at, code| [kind as u16, at, code];
    assert_eq!(
        rows,
        [
            row(UnitKind::Militia, 0, 1),
            row(UnitKind::Spearman, 0, 6),
            row(UnitKind::Knight, 1, 7),
            row(UnitKind::Scout, 1, 1),
            row(UnitKind::Villager, 2, 1),
        ]
    );
}

#[wasm_bindgen_test]
fn an_alternate_producer_keeps_its_own_code_in_the_army_mix() {
    use crate::building_ui::content;
    use aoe_simulation as sim;
    // Give two producers a common line, as for the Castle and Krepost.
    let mut menu = sim::BrowserContent::decode(&sim::browser_content_for(None)).unwrap();
    let other = UnitKind::Knight;
    menu.units[other as usize].line = sim::UnitKind::Militia;
    let old = content::replace_seat_rules(Some(std::sync::Arc::new(menu)));
    let parts = [UnitKind::Militia as u32, 1, other as u32, 1];
    let men = quote(&player(), 20, &parts);
    content::replace_seat_rules(old);
    assert_eq!(
        men[6..],
        [
            f64::from(UnitKind::Militia as u16),
            10.0,
            f64::from(other as u16),
            10.0
        ]
    );
}
