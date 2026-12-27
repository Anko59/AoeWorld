//! Deals between realms: the panel's order as JSON, and the open offers, the
//! truces and a realm's towns back to it.
use std::{cell::RefCell, rc::Rc};

use aoe_core::PlayerId;
use aoe_protocol::{DealAction, DiplomacyView, GameplayClientMessage};
use wasm_bindgen::prelude::*;

use super::{Client, orders};

#[wasm_bindgen(inline_js = r#"
export function diplomacy_deals(view) { window.aoeDiplomacy?.deals(view); }
export function deals_bind(order) { if (window.aoeBuildings) window.aoeBuildings.deal = order; }
"#)]
extern "C" {
    fn diplomacy_deals(view: &str);
    fn deals_bind(order: &js_sys::Function);
}

pub(crate) fn install(shared: Rc<RefCell<Client>>) {
    let callback = Closure::<dyn FnMut(u32, String)>::new(move |player, action: String| {
        order(&mut shared.borrow_mut(), player, &action);
    });
    deals_bind(callback.as_ref().unchecked_ref());
    callback.forget();
}

/// The panel calls with what `JSON.stringify` wrote of a `DealAction`.
fn order(client: &mut Client, player: u32, action: &str) {
    let (Ok(player), Ok(action)) = (u16::try_from(player), serde_json::from_str(action)) else {
        super::diplomacy_result(false);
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

pub(super) fn sync(client: &mut Client, view: &DiplomacyView) {
    let truces: Vec<_> = view
        .seats
        .iter()
        .filter(|seat| seat.truce_seconds > 0)
        .map(|seat| (seat.player, seat.truce_seconds))
        .collect();
    let json = serde_json::json!({
        "offers": view.offers,
        "seats_listed": view.seats_listed,
        "truces": truces,
    })
    .to_string();
    // The towns come once, when asked: an unchanged view is not sent again.
    if client.village.diplomacy.deals != json {
        diplomacy_deals(&json);
        client.village.diplomacy.deals = json;
    }
}
