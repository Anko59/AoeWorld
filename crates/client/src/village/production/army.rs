//! The far view's order to raise an army. The page keeps the number and the mix
//! it shows; every figure beside them and the order itself are made here.
use super::*;
use aoe_core::{ArmyMix, ArmyReports, FIXED_SUBUNITS_PER_TILE, ScreenPoint, WorldPosition};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = "
export function army_bind(quote, raise, cancel) { window.aoeNavigation?.production?.bind(quote, raise, cancel); }
export function army_armed() { return window.aoeNavigation?.production?.armed() ?? false; }
export function army_placed(x, y, inside) { window.aoeNavigation?.production?.placed(x, y, inside); }
export function army_orders(orders) { window.aoeNavigation?.production?.orders(orders); }
export function army_units(classes, rows) { window.aoeNavigation?.production?.units(classes, rows); }
export function army_answered(sequence, ok) { window.aoeNavigation?.production?.answered(sequence, ok); }
")]
extern "C" {
    fn army_bind(quote: &js_sys::Function, raise: &js_sys::Function, cancel: &js_sys::Function);
    fn army_armed() -> bool;
    fn army_placed(x: f64, y: f64, inside: bool);
    fn army_orders(orders: &js_sys::Array);
    fn army_units(classes: &js_sys::Array, rows: &[f64]);
    fn army_answered(sequence: f64, ok: bool);
}

/// The units of the menu as `[code, heading, availability]` rows, sorted by
/// heading. Classes with the same label share one heading.
pub(super) fn menu(units: &[(UnitKind, u8)]) -> (Vec<&'static str>, Vec<[u16; 3]>) {
    let mut sorted: Vec<_> = units
        .iter()
        .map(|&(kind, code)| (crate::building_ui::content::unit_class(kind), kind, code))
        .collect();
    aoe_core::sort_by_u64(&mut sorted, |row| row.0.menu_order() as u64);
    let mut labels = Vec::new();
    let mut rows = Vec::with_capacity(units.len());
    for (class, kind, code) in sorted {
        if labels.last().copied() != Some(class.label()) {
            labels.push(class.label());
        }
        rows.push([kind as u16, (labels.len() - 1) as u16, u16::from(code)]);
    }
    (labels, rows)
}

/// Hands the page every unit the player's buildings train now.
pub(crate) fn offer(client: &Client) {
    let units = super::super::commerce::offered(client);
    let (labels, rows) = menu(&units);
    let labels = labels.into_iter().map(wasm_bindgen::JsValue::from_str);
    let rows: Vec<f64> = rows.into_iter().flatten().map(f64::from).collect();
    army_units(&labels.collect(), &rows);
}

/// What the player trains now of the line of a kind chosen earlier: his own
/// upgrades change it, and so does a new match that lacks those of the last.
fn current(kind: UnitKind, researched: u128) -> UnitKind {
    use crate::building_ui::content;
    // A Castle and a Krepost share a line but train distinct actors. Follow
    // the selected actor's own upgrades before considering a saved mix from
    // a match in which the player had already researched a later rank.
    let rank = content::current(kind, researched);
    let code = aoe_simulation::UnitKind::CODES[rank as usize];
    if content::menu_rules().unit(code).is_some_and(|row| {
        row.sites
            .iter()
            .any(|site| row.trainable_at(site.building, researched))
    }) {
        rank
    } else {
        content::current(content::line(kind), researched)
    }
}

/// The men of each kind for `total` and the parts the page shows. Two kinds
/// that became the same by an upgrade are one.
fn mix(total: u32, parts: &[u32], researched: u128) -> ArmyMix {
    let mut kinds: Vec<(u16, u32)> = Vec::new();
    for row in parts.chunks_exact(2) {
        let kind = u16::try_from(row[0]).ok().and_then(UnitKind::from_code);
        let Some(kind) = kind.map(|kind| current(kind, researched) as u16) else {
            continue;
        };
        match kinds.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, part)) => *part = part.saturating_add(row[1]),
            None => kinds.push((kind, row[1])),
        }
    }
    ArmyMix::split(total, &kinds)
}

/// What an army costs: food, wood, gold and stone, then the food it eats a
/// minute and the minutes the stock lasts once it is paid and stands (negative
/// when nobody eats), then for every row of `parts` what its kind is now and
/// its men. A row that an upgrade made the same as an earlier one has none.
pub(super) fn quote(player: &GameplayPlayerState, total: u32, parts: &[u32]) -> Vec<f64> {
    let mix = mix(total, parts, player.researched);
    let (mut price, mut upkeep) = ([0.0; 4], 0.0);
    for &(code, men) in &mix.0 {
        let Some(kind) = UnitKind::from_code(code) else {
            continue;
        };
        let cost = availability::training_cost(kind, player.researched).unwrap_or_default();
        let each = [cost.food, cost.wood, cost.gold, cost.stone];
        for (sum, each) in price.iter_mut().zip(each) {
            *sum += f64::from(each) * f64::from(men);
        }
        upkeep += f64::from(kind.food_upkeep_weight()) * f64::from(men);
    }
    let eaten = f64::from(player.food_upkeep_per_minute) + upkeep;
    let left = (f64::from(player.stockpile.food) - price[0]).max(0.0);
    let lasts = if eaten > 0.0 { left / eaten } else { -1.0 };
    let mut values = price.to_vec();
    values.extend([upkeep, lasts]);
    let mut men = mix.0;
    for row in parts.chunks_exact(2) {
        let kind = u16::try_from(row[0]).ok().and_then(UnitKind::from_code);
        let code = kind.map(|kind| current(kind, player.researched) as u16);
        let at = men.iter().position(|(known, _)| Some(*known) == code);
        let own = at.map_or(0, |at| men.swap_remove(at).1);
        values.extend([code.map_or(-1.0, f64::from), f64::from(own)]);
    }
    values
}

fn player(client: &Client) -> Option<&GameplayPlayerState> {
    let owner = owner(client);
    client.village.players.iter().find(|p| p.player == owner)
}

/// Takes the click that sets the place of an army while the page waits for it.
pub(in super::super::super) fn click(client: &mut Client, point: ScreenPoint) -> bool {
    if !crate::playground::game::strategic::active(client) || !army_armed() {
        return false;
    }
    let [x, y] = crate::playground::game::strategic::world_at_screen(client, point);
    army_placed(x, y, position(client, x, y).is_some());
    true
}

fn position(client: &Client, x: f64, y: f64) -> Option<WorldPosition> {
    let inside = x.is_finite()
        && y.is_finite()
        && (0.0..f64::from(client.config.width_tiles)).contains(&x)
        && (0.0..f64::from(client.config.height_tiles)).contains(&y);
    let subunits = |tiles: f64| (tiles * f64::from(FIXED_SUBUNITS_PER_TILE)).round() as i64;
    let at = inside.then(|| WorldPosition::from_i64(subunits(x), subunits(y)));
    at?.ok().map(|at| client.config.snap_ground_position(at))
}

/// Sends the order and answers its number, or a negative one when it cannot be.
fn raise(client: &mut Client, x: f64, y: f64, total: u32, parts: &[u32]) -> f64 {
    let researched = player(client).map_or(0, |p| p.researched);
    let mix = mix(total, parts, researched);
    let Some(place) = position(client, x, y).filter(|_| mix.valid()) else {
        return -1.0;
    };
    let sequence = client.next_sequence;
    let sent = super::super::orders::send(
        client,
        Message::RaiseArmyOrder {
            sequence,
            place,
            mix,
        },
    );
    if sent { sequence as f64 } else { -1.0 }
}

fn cancel(client: &mut Client, order: u32) {
    let sequence = client.next_sequence;
    super::super::orders::send(client, Message::CancelArmyOrder { sequence, order });
}

pub(in super::super::super) fn acknowledge(sequence: u64, result: CommandResult) {
    army_answered(sequence as f64, result == CommandResult::Accepted);
}

/// Hands the open orders to the page: number, place in tiles, what they wait
/// for, their Captains and arrival times, then kind, wanted, trained and queued per line.
pub(in super::super::super) fn sync(armies: &ArmyReports) {
    let orders = js_sys::Array::new();
    for army in &armies.0 {
        let [x, y] = army.place.as_tiles();
        let mut row = vec![
            f64::from(army.id),
            x,
            y,
            f64::from(army.waits as u8),
            f64::from(army.captains),
            army.arrival_seconds.map_or(-1., |range| range[0] as f64),
            army.arrival_seconds.map_or(-1., |range| range[1] as f64),
        ];
        for line in &army.lines {
            row.extend([
                f64::from(line.kind),
                f64::from(line.wanted),
                f64::from(line.trained),
                f64::from(line.queued),
            ]);
        }
        orders.push(&js_sys::Float64Array::from(&row[..]).into());
    }
    army_orders(&orders);
}

pub(crate) fn install(shared: Rc<RefCell<Client>>) {
    let (viewer, canceller) = (shared.clone(), shared.clone());
    let quoted =
        Closure::<dyn FnMut(u32, Vec<u32>) -> Vec<f64>>::new(move |total, parts: Vec<u32>| {
            let client = viewer.borrow();
            player(&client).map_or_else(Vec::new, |player| quote(player, total, &parts))
        });
    let raised = Closure::<dyn FnMut(f64, f64, u32, Vec<u32>) -> f64>::new(
        move |x, y, total, parts: Vec<u32>| raise(&mut shared.borrow_mut(), x, y, total, &parts),
    );
    let cancelled = Closure::<dyn FnMut(u32)>::new(move |order| {
        cancel(&mut canceller.borrow_mut(), order);
    });
    army_bind(
        quoted.as_ref().unchecked_ref(),
        raised.as_ref().unchecked_ref(),
        cancelled.as_ref().unchecked_ref(),
    );
    quoted.forget();
    raised.forget();
    cancelled.forget();
}
