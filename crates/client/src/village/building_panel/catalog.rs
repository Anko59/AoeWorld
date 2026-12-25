//! Menu rules sent once when the client binds its gameplay callback.
use super::super::orders;
use crate::building_ui::{self, availability};
use aoe_protocol::{ResearchDiscount, Stockpile, UnitKind};

pub(super) fn refresh(
    researched: &'static std::thread::LocalKey<std::cell::Cell<u128>>,
    discounts: &'static std::thread::LocalKey<std::cell::RefCell<Vec<ResearchDiscount>>>,
) {
    researched.with(|value| value.set(0));
    discounts.with_borrow_mut(Vec::clear);
}

fn stock_values(stock: Stockpile) -> [f64; 4] {
    [stock.food, stock.wood, stock.gold, stock.stone].map(f64::from)
}

pub(super) fn values(researched: u128, discounts: &[ResearchDiscount]) -> Vec<f64> {
    let rules = building_ui::content::menu_rules();
    let mut values = Vec::new();
    for (building, rule) in rules.buildings.iter().zip(aoe_simulation::BUILDING_RULES) {
        let drop_off = rule
            .accepts
            .into_iter()
            .enumerate()
            .fold(0, |mask, (index, accepted)| {
                mask | u8::from(accepted) << index
            });
        values.extend([
            f64::from(building.age),
            f64::from(u8::from(building.buildable)),
            building.requires.map_or(-1.0, f64::from),
            f64::from(building.population_support),
            f64::from(drop_off),
        ]);
        let cost = availability::building_price(rule.kind, building.cost, researched);
        values.extend(stock_values(building_ui::stock(cost)));
        let attack = aoe_simulation::building_combat(rule.kind).attack;
        values.extend(attack.map_or([0.0; 3], |stats| {
            [stats.attack, stats.min_range.into(), stats.range.into()].map(f64::from)
        }));
    }
    for tech in &rules.techs {
        values.push(f64::from(tech.building));
        values.extend(stock_values(building_ui::stock(
            availability::research_price_with_discount(tech, researched, discounts),
        )));
    }
    for kind in UnitKind::ALL {
        values.extend([
            f64::from(u8::from(orders::can_form(kind))),
            f64::from(u8::from(orders::can_choose_stance(kind))),
        ]);
        values.extend(stock_values(
            availability::training_cost(kind, researched).unwrap_or_default(),
        ));
        values.push(f64::from(kind.food_upkeep_weight()));
    }
    values
}
