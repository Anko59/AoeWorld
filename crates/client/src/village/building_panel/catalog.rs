//! Menu rules sent once when the client binds its gameplay callback.
use super::super::orders;
use crate::building_ui::{self, availability};
use aoe_protocol::{ResearchDiscount, Stockpile, UnitKind};
use js_sys::Array;
use wasm_bindgen::JsValue;

#[cfg(test)]
mod tests;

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

/// The one technology list every menu reads: each technology of the seat, built
/// in or imported, as `[code, site, card cell, food, wood, gold, stone, name,
/// art, effect, seconds, spies service]`. The price is what the viewer pays now. Name, art and
/// effect are null for the built-in ones, which the page names and describes.
pub(super) fn research(researched: u128, discounts: &[ResearchDiscount]) -> Array {
    let rules = building_ui::content::menu_rules();
    let native = building_ui::content::native_roster();
    let native = native.as_deref().or(rules.roster.as_ref());
    let seat = native.and_then(|native| native.owner());
    let cells = aoe_simulation::research_cells(&rules.techs, |code| {
        native.map_or(0, |native| native.research_button(code))
    });
    let rows = Array::new();
    for tech in &rules.techs {
        let row = Array::new();
        let price = stock_values(building_ui::stock(
            availability::research_price_with_discount(tech, researched, discounts),
        ));
        let cell = cells[usize::from(tech.tech)];
        for value in [tech.tech, tech.building, cell].map(f64::from) {
            row.push(&JsValue::from_f64(value));
        }
        for value in price {
            row.push(&JsValue::from_f64(value));
        }
        let imported = seat.and_then(|seat| seat.technology(tech.tech));
        let identity =
            imported.filter(|_| usize::from(tech.tech) >= aoe_simulation::Tech::ALL.len());
        row.push(&identity.map_or(JsValue::NULL, |row| JsValue::from_str(&row.name)));
        row.push(&identity.map_or(JsValue::NULL, |row| {
            JsValue::from_f64(f64::from(row.native_id))
        }));
        row.push(&imported.map_or(JsValue::NULL, |row| JsValue::from_str(&row.effect)));
        row.push(&JsValue::from_f64(f64::from(tech.seconds)));
        row.push(&JsValue::from_bool(tech.spies_service));
        rows.push(&row);
    }
    rows
}

pub(super) fn values(researched: u128) -> Vec<f64> {
    let rules = building_ui::content::menu_rules();
    let mut values = vec![rules.buildings.len() as f64];
    for building in &rules.buildings {
        let kind = aoe_simulation::BuildingKind::CODES[building.kind as usize];
        let drop_off = building
            .accepts
            .into_iter()
            .enumerate()
            .fold(0, |mask, (index, accepted)| {
                mask | u8::from(accepted) << index
            });
        values.extend([
            f64::from(building.kind),
            f64::from(building.button),
            f64::from(building.age),
            f64::from(u8::from(building.buildable)),
            building.requires.map_or(-1.0, f64::from),
            f64::from(building.population_support),
            f64::from(drop_off),
        ]);
        let cost = availability::building_price(kind, building.cost, researched);
        values.extend(stock_values(building_ui::stock(cost)));
        let actor = rules
            .building(rules.current_building(kind, researched))
            .unwrap_or(building);
        values.extend(actor.attack.map_or([0.0; 4], |stats| {
            [
                stats.attack,
                stats.min_range.into(),
                stats.range.into(),
                stats.kind as u16,
            ]
            .map(f64::from)
        }));
    }
    values.push(rules.units.len() as f64);
    for unit in &rules.units {
        let kind = UnitKind::CODES[unit.combat.kind as usize];
        values.extend([
            f64::from(kind as u16),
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
