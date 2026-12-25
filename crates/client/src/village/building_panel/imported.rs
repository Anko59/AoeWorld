use super::{Client, availability, building_ui, owner};
use aoe_protocol::{
    BuildingKind, ConstructionState, GameplayClientMessage as Message, GameplayPlayerState,
    ResearchDiscount, Tech, UnitKind,
};
use aoe_simulation::civilisation::{PriceTarget, unit_production_price};
use js_sys::Array;
use wasm_bindgen::{JsValue, prelude::wasm_bindgen};

#[wasm_bindgen(
    inline_js = "export function native_catalog(rows) { window.aoeBuildings?.nativeCatalog(rows); } export function native_actions(rows) { window.aoeBuildings?.nativeActions(rows); } export function native_prices(rows) { window.aoeBuildings?.nativePrices(rows); }"
)]
extern "C" {
    fn native_catalog(rows: &Array);
    fn native_actions(rows: &[f64]);
    fn native_prices(rows: &[f64]);
}

fn protocol_kind(kind: aoe_simulation::UnitKind) -> Option<UnitKind> {
    UnitKind::from_code(kind as u16)
}

pub(super) fn install_catalog() {
    let rows = Array::new();
    let Some(catalogue) = building_ui::content::native_roster() else {
        native_catalog(&rows);
        return;
    };
    let insert = |category: u8,
                  code: u16,
                  name: &str,
                  id: u16,
                  prices: aoe_simulation::Stockpile,
                  naval: bool,
                  commands: [bool; 2],
                  eats: u32| {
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
        rows.push(&row);
    };
    let Some(mine) = catalogue.owner() else {
        native_catalog(&rows);
        return;
    };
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
                kind.is_imported_naval(),
                [
                    protocol_kind(*kind).is_some_and(super::super::orders::can_form),
                    protocol_kind(*kind).is_some_and(super::super::orders::can_choose_stance),
                ],
                kind.food_upkeep_weight(),
            );
        }
        for (kind, building) in &seat.buildings {
            insert(
                1,
                *kind as u16,
                &building.name,
                building.native_id,
                building.cost,
                building.attacks,
                [false; 2],
                0,
            );
        }
    }
    for (tech, r) in &mine.research {
        insert(
            2,
            *tech as u16,
            &r.name,
            r.native_id,
            mine.prices().research_price(*tech, 0, r.cost),
            false,
            [false; 2],
            0,
        );
    }
    native_catalog(&rows);
}

pub(super) fn update_prices(researched: u128, discounts: &[ResearchDiscount]) {
    let view = building_ui::content::native_roster();
    let Some(own) = view.as_ref().and_then(|view| view.owner()) else {
        return;
    };
    let mut rows = Vec::new();
    let mut append = |group, code, cost: aoe_simulation::Stockpile| {
        rows.extend([group, f64::from(code)]);
        rows.extend([cost.food, cost.wood, cost.gold, cost.stone].map(f64::from));
    };
    for (kind, unit) in &own.units {
        if let Some(training) = unit.combat.training {
            append(
                0.0,
                *kind as u16,
                unit_production_price(Some(own.prices()), *kind, researched, training.cost.into()),
            );
        }
    }
    for (kind, building) in &own.buildings {
        append(
            1.0,
            *kind as u16,
            own.prices()
                .price(PriceTarget::Building(*kind), researched, building.cost),
        );
    }
    for (tech, research) in &own.research {
        append(
            2.0,
            *tech as u16,
            availability::discounted(
                own.prices()
                    .research_price(*tech, researched, research.cost),
                discounts,
                *tech as u8,
            ),
        );
    }
    native_prices(&rows);
}

pub(super) fn update(
    client: &Client,
    player: Option<&GameplayPlayerState>,
    building: Option<&aoe_protocol::GameplayBuildingState>,
    builders: bool,
) {
    let view = building_ui::content::native_roster();
    let Some((own, player)) = view.as_ref().and_then(|v| v.owner()).zip(player) else {
        native_actions(&[]);
        return;
    };
    let mut actions = Vec::new();
    if builders {
        for &(kind, _) in &own.buildings {
            let kind = BuildingKind::from_code(kind as u8).unwrap_or(BuildingKind::TownCenter);
            let enabled = super::construction::enabled(client, kind, 1);
            actions.extend([1.0, f64::from(kind as u8), if enabled { 1.0 } else { 11.0 }]);
        }
    }
    if let Some(site) = building.filter(|b| b.player == owner(client)) {
        for &(kind, _) in &own.units {
            let kind = UnitKind::from_code(kind as u16).unwrap_or(UnitKind::Villager);
            let code = super::super::production::availability(client, kind).number();
            if code > 0.0 {
                actions.extend([0.0, f64::from(kind as u16), code]);
            }
        }
        let queued = client
            .village
            .buildings
            .iter()
            .filter(|site| site.player == owner(client))
            .flat_map(|site| site.queued_technologies())
            .fold(0, |mask, tech| mask | tech.bit());
        for (tech, row) in &own.research {
            if site.kind as u8 != row.site as u8
                || player.researched & tech.bit() != 0
                || (player.age as u8) < row.age as u8
                || row
                    .requirement
                    .is_some_and(|required| !required.met(player.researched))
            {
                continue;
            }
            let r = if site.construction != ConstructionState::Complete {
                availability::Availability::Construction
            } else if queued & tech.bit() != 0 {
                availability::Availability::ResearchBusy
            } else if site.production_queue.len() >= aoe_protocol::MAX_PRODUCTION_QUEUE {
                availability::Availability::QueueFull
            } else {
                let price = availability::discounted(
                    own.prices()
                        .research_price(*tech, player.researched, row.cost),
                    &player.research_discounts,
                    *tech as u8,
                );
                availability::cost(player.stockpile, building_ui::stock(price))
            };
            actions.extend([2.0, f64::from(*tech as u8), r.number()]);
        }
    }
    native_actions(&actions);
}

pub(super) fn research(client: &mut Client, code: u8) {
    let Some(tech) = Tech::from_code(code).filter(|tech| tech.is_imported()) else {
        return;
    };
    let Some(building) =
        super::super::production::selected(client).filter(|b| b.player == owner(client))
    else {
        return;
    };
    let message = Message::ResearchOrder {
        sequence: client.next_sequence,
        building_id: building.id,
        tech,
    };
    super::send(client, message);
}
