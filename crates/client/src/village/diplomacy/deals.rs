//! Deals between realms: the panel's order and what goes back to it, both as
//! flat numbers (`web/interface/diplomacy/wire.js` reads and writes them).
use std::{cell::RefCell, rc::Rc};

use aoe_core::{EntityId, PlayerId, ScreenPoint, TileCoord};
use aoe_protocol::{
    DealAction, DealClauses, DealTerms, DiplomacyView, DiplomaticStance, GameplayClientMessage,
};
use wasm_bindgen::prelude::*;

use super::{Client, orders};
use crate::playground::game::{map, strategic};

#[wasm_bindgen(inline_js = r#"
export function diplomacy_deals(offers, seats, truces) { window.aoeDiplomacy?.deals(offers, seats, truces); }
export function deals_bind(order) { if (window.aoeBuildings) window.aoeBuildings.deal = order; }
export function deals_pick(x, y, reach, side) { return window.aoeDiplomacy?.pick(x, y, reach, side) ?? false; }
export function deals_marks() { return window.aoeDiplomacy?.marks() ?? new Float64Array(0); }
export function deals_place(points) { window.aoeDiplomacy?.place(points); }
"#)]
extern "C" {
    fn diplomacy_deals(offers: &[f64], seats: &[f64], truces: &[f64]);
    fn deals_bind(order: &js_sys::Function);
    fn deals_pick(x: f64, y: f64, reach: f64, side: f64) -> bool;
    fn deals_marks() -> Vec<f64>;
    fn deals_place(points: &[f64]);
}

/// The width of a town's hit area on screen, in canvas pixels.
const PICK_PIXELS: f64 = 28.0;

/// A click while land is being picked for a deal, in either view.
pub(crate) fn pick_land(client: &Client, point: ScreenPoint) -> bool {
    let beside = ScreenPoint {
        x: point.x + PICK_PIXELS,
        y: point.y,
    };
    let (Some(at), Some(edge)) = (
        map::world_at_screen(client, point),
        map::world_at_screen(client, beside),
    ) else {
        return false;
    };
    let reach = (edge[0] - at[0]).hypot(edge[1] - at[1]).max(3.0);
    deals_pick(at[0], at[1], reach, client.config.width_tiles as f64)
}

/// Keeps the marks of picked towns on their tiles as the camera moves.
pub(crate) fn place_marks(client: &Client) {
    let tiles = deals_marks();
    if tiles.is_empty() {
        return;
    }
    let [width, height] = client.camera.viewport;
    let mut points = Vec::with_capacity(tiles.len());
    for tile in tiles.chunks_exact(2) {
        let screen = strategic::screen_position(client, [tile[0], tile[1]]);
        points.extend([screen.x / width, screen.y / height]);
    }
    deals_place(&points);
}

pub(crate) fn install(shared: Rc<RefCell<Client>>) {
    let callback = Closure::<dyn FnMut(u32, Vec<f64>)>::new(move |player, words: Vec<f64>| {
        order(&mut shared.borrow_mut(), player, &words);
    });
    deals_bind(callback.as_ref().unchecked_ref());
    callback.forget();
}

/// `words`: the action's code, then the offer's number or its terms.
fn action_of(words: &[f64]) -> Option<DealAction> {
    let offer = || words.get(1).map(|&id| id as u32);
    Some(match *words.first()? as u32 {
        0 => DealAction::Offer(terms_of(&words[1..])?),
        1 => DealAction::Accept { offer: offer()? },
        2 => DealAction::Refuse { offer: offer()? },
        3 => DealAction::Withdraw { offer: offer()? },
        4 => DealAction::Seats,
        _ => return None,
    })
}

/// Truce, stance, four resources given, four wanted, the length of the four
/// lists of land and then the lists themselves.
fn terms_of(words: &[f64]) -> Option<DealTerms> {
    let (head, mut ids) = words.split_at_checked(14)?;
    let mut list = |length: f64| -> Option<Vec<EntityId>> {
        let (mine, rest) = ids.split_at_checked(length as usize)?;
        ids = rest;
        Some(mine.iter().map(|&id| EntityId(id as u32)).collect())
    };
    let mut side = |resources: &[f64], lengths: &[f64]| {
        Some(DealClauses {
            domains: list(lengths[0])?,
            provinces: list(lengths[1])?,
            resources: std::array::from_fn(|i| resources[i] as u32),
        })
    };
    Some(DealTerms {
        give: side(&head[2..6], &head[10..12])?,
        want: side(&head[6..10], &head[12..14])?,
        truce_seconds: head[0] as u32,
        stance: match head[1] as i32 {
            0 => Some(DiplomaticStance::Enemy),
            1 => Some(DiplomaticStance::Neutral),
            2 => Some(DiplomaticStance::Ally),
            _ => None,
        },
    })
}

fn order(client: &mut Client, player: u32, words: &[f64]) {
    let (Ok(player), Some(action)) = (u16::try_from(player), action_of(words)) else {
        super::diplomacy_result(false, false);
        return;
    };
    let asks = matches!(action, DealAction::Seats);
    let message = GameplayClientMessage::DealOrder {
        sequence: client.next_sequence,
        player: PlayerId(player),
        action,
    };
    if asks {
        // A question: it must not take the place of an order awaiting its answer.
        orders::send(client, message);
    } else {
        super::send(client, message);
    }
}

fn terms_words(terms: &DealTerms, words: &mut Vec<f64>) {
    words.push(f64::from(terms.truce_seconds));
    words.push(terms.stance.map_or(-1.0, |stance| f64::from(stance as u8)));
    let sides = [&terms.give, &terms.want];
    for side in sides {
        words.extend(side.resources.map(f64::from));
    }
    for side in sides {
        words.push(side.domains.len() as f64);
        words.push(side.provinces.len() as f64);
    }
    for side in sides {
        let ids = side.domains.iter().chain(&side.provinces);
        words.extend(ids.map(|id| id.0 as f64));
    }
}

fn tile_words(tile: TileCoord) -> [f64; 2] {
    [f64::from(tile.x), f64::from(tile.y)]
}

pub(super) fn sync(client: &mut Client, view: &DiplomacyView) {
    let mut offers = Vec::new();
    for offer in &view.offers {
        offers.extend([
            f64::from(offer.id),
            f64::from(offer.from.0),
            f64::from(offer.to.0),
            f64::from(offer.seconds_left),
        ]);
        terms_words(&offer.terms, &mut offers);
    }
    let mut seats = Vec::new();
    if let Some(listed) = &view.seats_listed {
        seats.push(f64::from(listed.player.0));
        for seat in &listed.seats {
            seats.push(seat.id.0 as f64);
            seats.extend(tile_words(seat.tile));
            seats.push(seat.governor.map_or(-1.0, |id| id.0 as f64));
            seats.extend([seat.from_capital, seat.people].map(|n| n.map_or(-1.0, f64::from)));
        }
    }
    let truces: Vec<f64> = view
        .seats
        .iter()
        .filter(|seat| seat.truce_seconds > 0)
        .flat_map(|seat| [f64::from(seat.player.0), f64::from(seat.truce_seconds)])
        .collect();
    // The towns come once, when asked: an unchanged view is not sent again.
    let words = (offers, seats, truces);
    if client.village.diplomacy.deals != words {
        diplomacy_deals(&words.0, &words.1, &words.2);
        client.village.diplomacy.deals = words;
    }
}
