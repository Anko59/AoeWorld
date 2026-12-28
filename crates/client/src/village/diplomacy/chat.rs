use super::{Client, orders};
use aoe_core::{MatchChatAudience, MatchChatBody, MatchChatEntry, PlayerId};
use aoe_protocol::GameplayClientMessage;
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = "
export function bind_match_chat(callback) { window.aoeDiplomacy?.bindChat?.(callback); }
export function update_match_chat(entries) { window.aoeDiplomacy?.chat?.(entries); }
export function match_chat_result(accepted, unmet) { window.aoeDiplomacy?.chatResult?.(accepted, unmet); }
")]
extern "C" {
    fn bind_match_chat(callback: &js_sys::Function);
    fn update_match_chat(entries: &js_sys::Array);
    pub(super) fn match_chat_result(accepted: bool, unmet: bool);
}

pub(in super::super::super) fn install(shared: Rc<RefCell<Client>>) {
    let callback = Closure::<dyn FnMut(u32, u32, String, bool)>::new(
        move |channel, target, text: String, require_slash| {
            let audience = match channel {
                0 => MatchChatAudience::Allies,
                1 => {
                    let Ok(target) = u16::try_from(target) else {
                        match_chat_result(false, false);
                        return;
                    };
                    MatchChatAudience::Private(PlayerId(target))
                }
                2 => MatchChatAudience::Everyone,
                _ => return,
            };
            let Some(body) = MatchChatBody::parse(&text, require_slash) else {
                match_chat_result(false, false);
                return;
            };
            let mut client = shared.borrow_mut();
            let sequence = client.next_sequence;
            let order = GameplayClientMessage::MatchChatOrder {
                sequence,
                audience,
                body,
            };
            if orders::send(&mut client, order) {
                client.village.diplomacy.pending_chat = Some(sequence);
            } else {
                match_chat_result(false, false);
            }
        },
    );
    bind_match_chat(callback.as_ref().unchecked_ref());
    callback.forget();
}

pub(super) fn update(entries: &[MatchChatEntry]) {
    let entries = entries.iter().map(row).collect::<js_sys::Array>();
    update_match_chat(&entries);
}

fn row(entry: &MatchChatEntry) -> JsValue {
    let (channel, target) = match entry.audience {
        MatchChatAudience::Allies => (0, 0),
        MatchChatAudience::Private(player) => (1, u32::from(player.0)),
        MatchChatAudience::Everyone => (2, 0),
    };
    let (taunt, text) = match &entry.body {
        MatchChatBody::Text(text) => (0, JsValue::from_str(text)),
        MatchChatBody::Taunt(code) => (u32::from(*code), JsValue::NULL),
    };
    let row = [
        entry.id as u32,
        (entry.id >> 32) as u32,
        u32::from(entry.from.0),
        channel,
        target,
        taunt,
    ]
    .into_iter()
    .map(JsValue::from)
    .collect::<js_sys::Array>();
    row.push(&text);
    row.into()
}
