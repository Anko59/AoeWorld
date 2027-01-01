//! Bounded numeric building presentation; no DOM rules duplicate the simulation.
use super::{Client, construction, orders::send, owner};
use crate::{
    building_ui::{self, availability},
    playground::game::map,
};
use aoe_protocol::{
    BuildingKind, ConstructionState, GameplayClientMessage as Message, Tech, UnitKind,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};

mod catalog;
mod imported;

thread_local! {
    static PRICE_RESEARCH: Cell<u128> = const { Cell::new(0) };
    static PRICE_DISCOUNTS: std::cell::RefCell<Vec<aoe_protocol::ResearchDiscount>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[wasm_bindgen(
    inline_js = "export function buildings_update(v, tower) { window.aoeBuildings?.update(v, tower); } export function placement_update(v, plan) { window.aoeBuildings?.preview(v, plan); } export function age_progress_update(age, fraction) { window.aoeBuildings?.ageProgress(age, fraction); } export function buildings_bind(callback, catalog, research) { window.aoeBuildings.catalog(catalog, research); window.aoeBuildings.bind(callback); } export function buildings_catalog(catalog, research) { window.aoeBuildings?.catalog(catalog, research); }"
)]
extern "C" {
    fn buildings_update(v: &[f64], tower: &[f64]);
    pub(super) fn placement_update(v: &[f64], plan: &str);
    fn age_progress_update(age: f64, fraction: f64);
    fn buildings_catalog(catalog: &[f64], research: &js_sys::Array);
    #[wasm_bindgen(catch)]
    fn buildings_bind(
        callback: &js_sys::Function,
        catalog: &[f64],
        research: &js_sys::Array,
    ) -> Result<(), JsValue>;
}

fn publish_catalog(researched: u128, discounts: &[aoe_protocol::ResearchDiscount]) {
    buildings_catalog(
        &catalog::values(researched),
        &catalog::research(researched, discounts),
    );
}

/// Target age (1 Feudal, 2 Castle, 3 Imperial) and completed fraction of the
/// owner's age-up research, found on whichever building carries it, so the top
/// bar needs no selection. `None` while no age is being researched.
pub(super) fn age_research_progress<'a>(
    buildings: impl IntoIterator<Item = &'a aoe_protocol::GameplayBuildingState>,
    owner: aoe_core::PlayerId,
) -> Option<(u8, f64)> {
    buildings
        .into_iter()
        .filter(|b| b.player == owner)
        .filter_map(|b| b.production_queue.first())
        .find_map(|r| {
            let age = match r.kind.technology()? {
                Tech::FeudalAge => 1,
                Tech::CastleAge => 2,
                Tech::ImperialAge => 3,
                _ => return None,
            };
            Some((
                age,
                (r.progress_ticks as f64 / r.total_ticks.max(1) as f64).clamp(0.0, 1.0),
            ))
        })
}

#[inline(never)]
pub(super) fn update(client: &Client, scale: f64) {
    let own = super::own_buildings(client, owner(client));
    let (age, fraction) = age_research_progress(own, owner(client)).unwrap_or((0, 0.0));
    age_progress_update(f64::from(age), fraction);
    let player = client
        .village
        .players
        .iter()
        .find(|p| p.player == owner(client));
    let researched = player.map_or(0, |player| player.researched);
    let discounts = player.map_or(&[][..], |player| player.research_discounts.as_slice());
    let price_research = (researched & Tech::Shipwright.bit())
        | building_ui::content::native_roster()
            .as_ref()
            .and_then(|roster| roster.owner())
            .map_or(0, |seat| seat.price_research(researched));
    let upgrades = building_ui::content::menu_rules().building_techs;
    let price_research = price_research | (researched & upgrades);
    let known = PRICE_RESEARCH.replace(price_research);
    if (known ^ price_research) & upgrades != 0 {
        imported::install_catalog(price_research);
    }
    let research_changed = known != price_research;
    let discounts_changed = PRICE_DISCOUNTS.with_borrow(|known| known.as_slice() != discounts);
    if discounts_changed {
        PRICE_DISCOUNTS.with_borrow_mut(|known| *known = discounts.to_vec());
    }
    if research_changed || discounts_changed {
        publish_catalog(price_research, discounts);
    }
    super::hud::spies::quote(player);
    let completed = construction::completed(client);
    // Age, selected kind, HP, max HP, construction, farm food,
    // research availability, build availability and viewport foundations.
    let mut v = vec![0.0; 6 + Tech::CODE_COUNT];
    v[1] = -1.0;
    v[4] = 1000.0;
    v[5] = -1.0;
    if let Some(p) = player {
        v[0] = p.age as u8 as f64;
    }
    let rules = building_ui::content::menu_rules();
    let b = super::production::selected(client);
    if let Some(b) = b {
        v[1] = b.kind as u8 as f64;
        v[2] = f64::from(b.hp);
        v[3] = f64::from(b.max_hp);
        v[4] = f64::from(b.progress_permille);
        v[5] = b.food_remaining.map_or(-1.0, f64::from);
        let queued = client
            .village
            .buildings
            .iter()
            .filter(|site| site.player == owner(client))
            .flat_map(|site| site.queued_technologies())
            .fold(0, |mask, tech| mask | tech.bit());
        for r in &rules.techs {
            if r.building != b.kind as u8 {
                continue;
            }
            if rules.redundant_research(r, queued | player.map_or(0, |p| p.researched)) {
                continue;
            }
            let duplicate = queued & ((1_u128 << r.tech) | r.excludes) != 0;
            v[6 + usize::from(r.tech)] =
                availability::research(b, player, owner(client), completed, duplicate, r).number();
        }
    }
    let builders = player.is_some() && construction::allows_land_placement(client);
    let ships = player.is_some() && !construction::ship_builders(client).is_empty();
    let build_menu = availability::BuildMenu::new(player, completed, builders, ships);
    for kind in BuildingKind::CODES {
        let bound = aoe_simulation::BuildingKind::from_code(kind as u8)
            .and_then(|code| rules.building(code))
            .is_some_and(|r| r.buildable);
        v.push(f64::from(u8::from(bound && build_menu.enabled(kind, 1))));
    }
    let viewport = client.camera.viewport.map(|size| size * scale);
    // No bar for a foundation nobody has started (a row of twenty planned
    // buildings would be a wall of bars), and none in the far view, which
    // draws foundations as plain markers.
    let far = crate::playground::game::strategic::active(client);
    let foundations: Vec<_> = client
        .village
        .buildings
        .iter()
        .filter(|b| {
            !far && b.construction == ConstructionState::UnderConstruction
                && b.progress_permille > 0
        })
        .filter_map(|b| {
            let p = map::screen_position(client, super::building_center(b));
            let p = [p.x * scale, p.y * scale];
            // The CSS bar is 70px wide; the shared gutter also keeps its
            // raised text when only that text overlaps a viewport edge.
            crate::hud_visibility::visible(p, p[1] - 24.0, viewport, false)
                .then_some((p, b.progress_permille))
        })
        .collect();
    // A seat being occupied carries the same bar, with a negative value.
    let taken: Vec<_> = client
        .village
        .buildings
        .iter()
        .filter(|b| !far && b.flags.occupation() > 0 && super::garrison::is_seat(b))
        .filter_map(|b| {
            let p = map::screen_position(client, super::building_center(b));
            let p = [p.x * scale, p.y * scale];
            crate::hud_visibility::visible(p, p[1] - 24.0, viewport, false)
                .then_some((p, super::garrison::occupation_percent(b.flags)))
        })
        .collect();
    v.push((foundations.len() + taken.len()) as f64);
    for (p, progress) in foundations {
        v.extend_from_slice(&[p[0], p[1], f64::from(progress)]);
    }
    for (p, percent) in taken {
        v.extend_from_slice(&[p[0], p[1], -10.0 * f64::from(percent)]);
    }
    let count = v.len();
    v.push(0.0);
    if let Some(b) = b.filter(|b| b.player == owner(client)) {
        let site = aoe_simulation::BuildingKind::CODES[b.kind as usize];
        for code in rules.training_kinds() {
            let kind = UnitKind::CODES[code as usize];
            let reason = super::production::availability(client, kind).number();
            if reason > 0.0 {
                let cell = rules
                    .train_place(site, code)
                    .or_else(|| rules.unit(code)?.buttons.first().map(|r| r.1))
                    .unwrap_or(0);
                v[count] += 1.0;
                v.extend([f64::from(code as u16), reason, f64::from(cell)]);
            }
        }
    }
    v.push(
        b.and_then(|b| availability::primary_training(b, player))
            .map_or(-1.0, |kind| kind as u16 as f64),
    );
    let market = b.is_some_and(|b| {
        b.kind == aoe_protocol::BuildingKind::Market
            && b.player == owner(client)
            && b.construction == ConstructionState::Complete
    });
    v.extend(match player {
        Some(p) => building_ui::market_panel(market, p.market_prices, p.stockpile, p.researched),
        None => [0.0; 15],
    });
    let reseeds = b.map_or(0, |b| b.farm_reseeds);
    let mill = b.is_some_and(|b| {
        b.kind == aoe_protocol::BuildingKind::Mill
            && b.player == owner(client)
            && b.construction == ConstructionState::Complete
    });
    let cost = building_ui::rules(aoe_protocol::BuildingKind::Farm)
        .cost
        .wood;
    v.extend([
        f64::from(reseeds),
        f64::from(u8::from(
            mill && reseeds < 99 && player.is_some_and(|p| p.stockpile.wood >= cost),
        )),
        f64::from(u8::from(mill && reseeds > 0)),
        f64::from(cost),
    ]);
    v.extend(super::automation::state(client));
    super::garrison::present(client);
    v.extend(super::navy::state(client, scale));
    v.push(f64::from(u8::from(
        b.and_then(|b| b.production_queue.first())
            .is_some_and(|entry| entry.kind.unit().is_some())
            && player.is_some_and(|p| p.population_used >= p.population_cap),
    )));
    let tower = b.and_then(|b| building_ui::tower_base_defence(b.kind));
    buildings_update(&v, tower.as_ref().map_or(&[][..], |stats| stats.as_slice()));
}

/// Far-view research and bulk trade name their building instead of using the
/// selection. Ownership and completion are checked here and again by the server.
#[inline(never)]
fn far_commerce_order(client: &mut Client, action: u32, code: usize, target: u32, lots: u32) {
    let building_id = aoe_core::EntityId(target);
    let usable = |kind: Option<aoe_protocol::BuildingKind>| {
        client.village.buildings.iter().any(|b| {
            b.id == building_id
                && b.player == owner(client)
                && b.construction == ConstructionState::Complete
                && kind.is_none_or(|kind| b.kind == kind)
        })
    };
    let sequence = client.next_sequence;
    let message = if action == 12 {
        let Some(tech) = tech_at(code) else {
            return;
        };
        if !usable(None) {
            return;
        }
        Message::ResearchOrder {
            sequence,
            building_id,
            tech,
        }
    } else {
        if code >= 6
            || !(1..=aoe_protocol::MARKET_MAX_LOTS).contains(&lots)
            || !usable(Some(aoe_protocol::BuildingKind::Market))
        {
            return;
        }
        Message::MarketTradeOrder {
            sequence,
            building_id,
            resource: aoe_protocol::TradeResource::ALL[code % 3],
            buy: code < 3,
            lots,
        }
    };
    send(client, message);
}

// All menu controls, portraits and idle buttons enter through this callback.
#[inline(never)]
pub(in super::super) fn install(shared: Rc<RefCell<Client>>) -> Result<(), JsValue> {
    let deals = shared.clone();
    let callback = Closure::<dyn FnMut(u32, u32, u32, u32, u32)>::new(
        move |action, code, target, lots, shift| {
            let mut client = shared.borrow_mut();
            if action == 25 {
                let entry_id = (u64::from(lots) << 32) | u64::from(code);
                super::production::cancel(
                    &mut client,
                    aoe_core::EntityId(target),
                    entry_id,
                    shift != 0,
                );
            } else {
                menu_order(&mut client, action, code, target, lots);
            }
        },
    );
    buildings_bind(
        callback.as_ref().unchecked_ref(),
        &catalog::values(0),
        &catalog::research(0, &[]),
    )?;
    imported::install_catalog(0);
    callback.forget();
    super::diplomacy::deals::install(deals);
    Ok(())
}

/// The technology a menu order names by its code.
fn tech_at(code: usize) -> Option<Tech> {
    u8::try_from(code).ok().and_then(Tech::from_code)
}

fn menu_order(client: &mut Client, action: u32, code: u32, target: u32, lots: u32) {
    let research_end = Tech::CODE_COUNT;
    match (action, code) {
        (0, code) if code as usize == research_end + 4 => super::automation::toggle(client),
        (0 | 2, _) => selected_building_order(client, action, code as usize),
        (1, _) => {
            if let Some(kind) = u16::try_from(code).ok().and_then(UnitKind::from_code) {
                super::production::train(client, kind, lots == 5);
            }
        }
        (27, _)
            if let Some(kind) = u8::try_from(code).ok().and_then(BuildingKind::from_code)
                && building_ui::content::menu_rules()
                    .buildings
                    .iter()
                    .any(|row| row.kind == kind as u8 && row.buildable) =>
        {
            construction::arm(client, kind)
        }
        (3, 1) => super::orders::stop(client),
        (3, 2) => arm_move(client, "move"),
        (3, 4) => super::orders::delete(client),
        (4, _) => super::navy::arm_unload(client),
        (5, _) => super::orders::formation(client, code),
        (6, 0) => {
            if super::selection::owned_units(client)
                .any(|unit| super::orders::can_attack_move(unit.kind))
            {
                construction::cancel(client);
                arm_move(client, "attack-move");
            }
        }
        (6, 1) => {
            if super::selection::owned_units(client)
                .any(|unit| super::orders::can_patrol(unit.kind))
            {
                construction::cancel(client);
                arm_move(client, "patrol");
            }
        }
        (7, _) => super::orders::stance(client, code),
        (8, _) => arm_move(client, "captain-pacify"),
        (9 | 10, _) => super::steward::captain_command(client, action, code),
        (11, _) => construction::cancel(client),
        (12 | 13, _) => far_commerce_order(client, action, code as usize, target, lots),
        (20, _) => super::relics::menu_action(client, code),
        (21..=24 | super::diplomacy::ALLIED_VICTORY_ACTION, _) => {
            super::diplomacy::command(client, action, code, target, lots);
        }
        (14, _) => {
            if let Some((id, position)) = client
                .village
                .buildings
                .iter()
                .find(|b| b.id.0 == target && b.player == owner(client) && b.hp > 0)
                .map(|b| (b.id, super::building_center(b)))
            {
                client.selected.building(id);
                map::center_on_world(client, position);
            }
        }
        (15, _) => super::garrison::menu_action(client, code, aoe_core::EntityId(target)),
        (16, _) => super::selection::portrait_click(client, aoe_core::EntityId(target), code),
        (17, _) => super::selection::idle_button(client, code == 1, target != 0),
        (29, _) => super::selection::by_job(client, code), // villager job tile (#2000)
        (18, 15) if target <= 101 => {
            let message = Message::ManagerReserveOrder {
                sequence: client.next_sequence,
                share: u8::try_from(target).ok().filter(|n| *n <= 100),
            };
            send(client, message);
        }
        (18, 0..=14 | 21) => super::steward::menu_order(client, code, target, None),
        (31, _) => super::steward::targeting::arm(client, code),
        (32, _) => construction::compound::arm_compound(client, code as usize, lots as usize),
        (33, _) => construction::compound::arm_own(client, code as usize),
        (34, _) => construction::compound::turn(client),
        _ => (),
    }
}

pub(in super::super) fn refresh_catalog() {
    catalog::refresh(&PRICE_RESEARCH, &PRICE_DISCOUNTS);
    publish_catalog(0, &[]);
    imported::install_catalog(0);
}

fn arm_move(client: &mut Client, mode: &str) {
    client.village.clear_move_cursor();
    client.village.garrison_cursor = false;
    client.village.unload_cursor = false;
    client.village.attack_move = mode == "attack-move";
    client.village.patrol_move = mode == "patrol";
    client.village.captain_pacify = mode == "captain-pacify";
    client.village.move_cursor = true;
    let _ = client.canvas.set_attribute("data-order-mode", mode);
}

fn selected_building_order(client: &mut Client, action: u32, code: usize) {
    let Some(building_id) = super::production::selected(client)
        .filter(|building| building.player == owner(client))
        .map(|building| building.id)
    else {
        return;
    };
    let sequence = client.next_sequence;
    let research_end = Tech::CODE_COUNT;
    let message = match (action, code) {
        (0, i) if i < research_end => {
            let Some(tech) = tech_at(i) else {
                return;
            };
            Message::ResearchOrder {
                sequence,
                building_id,
                tech,
            }
        }
        (0, i) if i == research_end => Message::CancelConstructionOrder {
            sequence,
            building_id,
        },
        (0, i) if i == research_end + 2 || i == research_end + 3 => Message::FarmReseedOrder {
            sequence,
            building_id,
            add: i == research_end + 2,
        },
        (2, 0..=2) => Message::MarketBuy {
            sequence,
            building_id,
            resource: aoe_protocol::TradeResource::ALL[code],
        },
        (2, 3..=5) => Message::MarketSell {
            sequence,
            building_id,
            resource: aoe_protocol::TradeResource::ALL[code - 3],
        },
        _ => return,
    };
    send(client, message);
}
