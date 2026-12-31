//! Identity, class and combat information for every civilisation in view.
use super::building_ui;
use aoe_protocol::UnitKind;
use js_sys::Array;
use wasm_bindgen::{JsValue, prelude::wasm_bindgen};

#[wasm_bindgen(
    inline_js = "export function native_catalog(rows) { window.aoeBuildings?.nativeCatalog(rows); } "
)]
extern "C" {
    fn native_catalog(rows: &Array);

}

#[wasm_bindgen(
    inline_js = "export function captain_cards(rows) { window.aoeCaptains = new Map(rows); } "
)]
extern "C" {
    fn captain_cards(rows: &Array);
}

/// How each civilisation's Captain fights and which hero he is, for the page's cards.
/// The page knows whose card it shows by the civilisation's name; the catalogue below
/// keeps one row for each kind, the viewer's own.
fn install_captain_cards() {
    let rows = Array::new();
    for &(civ, _, _) in aoe_core::CIV_TITLES {
        let Some((speciality, hero)) = aoe_core::captain(civ) else {
            continue;
        };
        let Some(general) = aoe_core::manager_art_unit(civ, "General") else {
            continue;
        };
        let card = Array::of3(
            &JsValue::from_str(speciality.leads()),
            &JsValue::from_f64(f64::from(hero)),
            &JsValue::from_f64(f64::from(general)),
        );
        rows.push(&Array::of2(&JsValue::from_str(civ), &card));
    }
    captain_cards(&rows);
}

fn protocol_kind(kind: aoe_simulation::UnitKind) -> Option<UnitKind> {
    UnitKind::from_code(kind as u16)
}

pub(super) fn install_catalog(researched: u128) {
    let rows = Array::new();
    let Some(catalogue) = building_ui::content::native_roster() else {
        native_catalog(&rows);
        return;
    };
    install_captain_cards();
    let insert = |category: u8,
                  code: u16,
                  name: &str,
                  id: u16,
                  prices: aoe_simulation::Stockpile,
                  naval: bool,
                  commands: [bool; 2],
                  eats: u32,
                  class: &str,
                  period: u32| {
        let row = Array::new();
        for value in [
            f64::from(category),
            f64::from(code),
            f64::from(id),
            f64::from(prices.food),
            f64::from(prices.wood),
            f64::from(prices.gold),
            f64::from(prices.stone),
            f64::from(u8::from(naval)),
        ] {
            row.push(&JsValue::from_f64(value));
        }
        row.push(&JsValue::from_str(name));
        // Formation and stance commands follow the unit's combat data.
        for allowed in commands {
            row.push(&JsValue::from_f64(f64::from(u8::from(allowed))));
        }
        row.push(&JsValue::from_f64(f64::from(eats)));
        row.push(&JsValue::from_str(class));
        row.push(&JsValue::from_f64(f64::from(period)));
        rows.push(&row);
    };
    let Some(mine) = catalogue.owner() else {
        native_catalog(&rows);
        return;
    };
    let menu = building_ui::content::menu_rules();
    for seat in catalogue.civilisations().chain(std::iter::once(mine)) {
        for (kind, unit) in &seat.units {
            let stock = unit.combat.training.map(|t| t.cost).unwrap_or_default();
            insert(
                0,
                *kind as u16,
                &unit.name,
                unit.native_id,
                aoe_simulation::Stockpile {
                    food: stock.food,
                    wood: stock.wood,
                    gold: stock.gold,
                    stone: stock.stone,
                },
                kind.is_naval(),
                [
                    protocol_kind(*kind).is_some_and(super::super::orders::can_form),
                    protocol_kind(*kind).is_some_and(super::super::orders::can_choose_stance),
                ],
                kind.food_upkeep_weight(),
                kind.class(Some(unit.unit_class)).label(),
                unit.combat.attack_period_centiseconds,
            );
        }
        for (kind, building) in &seat.buildings {
            let actor = if std::ptr::eq(seat, mine) {
                menu.current_building(*kind, researched)
            } else {
                *kind
            };
            let building = seat.building(actor).unwrap_or(building);
            insert(
                1,
                *kind as u16,
                &building.name,
                building.native_id,
                building.cost,
                building.attack.is_some(),
                [false; 2],
                0,
                "",
                0,
            );
        }
    }
    native_catalog(&rows);
}
