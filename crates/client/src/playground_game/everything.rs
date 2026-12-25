//! What this page watches. A player may see the whole map: this connection
//! alone sees the live world without fog, the game goes on unchanged for every
//! other seat. A spectator (`?spectate=1`) holds no seat: it sees the whole map
//! or one player's view, and its camera may follow an army.
//!
//! The spectator's panel (`web/interface/spectate`) writes its choice into
//! `#spectator`'s data attributes and sends it a `watch` event, or a `choose`
//! event to leave the whole map for the named player's own view.
use super::*;
use aoe_core::PlayerId;
use web_sys::Event;

#[derive(Default)]
pub struct Watching {
    pub everything: bool,
    /// This page holds no seat.
    pub spectator: bool,
    player: Option<PlayerId>,
    follow: Option<Follow>,
}

struct Follow {
    unit: Option<EntityId>,
    /// Where the panel last knew it, for a unit outside the camera's units.
    at: [f64; 2],
    /// Where the last step left the camera; somewhere else, a hand moved it.
    left: Option<[f64; 2]>,
}

/// Part of the way to the followed army the camera goes in a second.
const CATCH_UP: f64 = 3.0;
/// Tiles beyond which the camera jumps instead of gliding.
const JUMP: f64 = 120.0;

impl Watching {
    pub(crate) fn from_page(query: Option<&web_sys::UrlSearchParams>) -> Self {
        let spectator = query.and_then(|query| query.get("spectate")).is_some();
        Self {
            everything: spectator,
            spectator,
            ..Self::default()
        }
    }

    /// The player whose view a spectator chose.
    pub(crate) fn player(&self) -> Option<PlayerId> {
        self.player
    }

    pub(super) fn following(&self) -> bool {
        self.follow.is_some()
    }
}

/// The first message of a connection.
pub(super) fn hello(client: &Client) -> GameplayClientMessage {
    let version = GAMEPLAY_VERSION;
    if client.watching.spectator {
        GameplayClientMessage::Spectate { version }
    } else {
        GameplayClientMessage::Hello {
            version,
            resume_token: client.token,
        }
    }
}

/// The menu button: shows everything, or one player's own view again.
pub(crate) fn toggle(client: &mut Client) {
    client.watching.everything = !client.watching.everything;
    ask(client);
    show_anew(client);
}

/// A new connection starts as the server starts it: a player with its own
/// view, a spectator with the whole map.
pub(super) fn resume(client: &mut Client) {
    if let Some(player) = client.watching.player {
        send(client, &GameplayClientMessage::Watch { player });
    }
    if client.watching.everything || client.watching.spectator {
        ask(client);
    } else {
        label(client);
    }
}

/// The answer comes with the next view, also while the match is paused.
fn show_anew(client: &mut Client) {
    subscription::reset(client);
    subscribe(client);
}

fn send(client: &mut Client, message: &GameplayClientMessage) {
    if let Ok(bytes) = encode_gameplay_client(message) {
        let _ = network::send(client, &bytes);
    }
}

fn ask(client: &mut Client) {
    let on = client.watching.everything;
    send(client, &GameplayClientMessage::SeeEverything { on });
    label(client);
}

/// The server refused (another person plays too): the button tells the truth
/// again and the wish is not repeated on the next connection.
pub(super) fn answered(client: &mut Client, code: u16) {
    if code == 403 && client.watching.everything && !client.watching.spectator {
        client.watching.everything = false;
        label(client);
    }
}

fn label(client: &Client) {
    let on = client.watching.everything;
    let own = if client.watching.spectator {
        "Show this player's view"
    } else {
        "Show my own view"
    };
    if let Some(button) = client.document.get_element_by_id("see-everything") {
        let _ = button.set_attribute("aria-pressed", if on { "true" } else { "false" });
        button.set_text_content(Some(if on { own } else { "See the whole map" }));
    }
}

/// Hears the spectator's panel.
pub(crate) fn listen(shared: &Rc<RefCell<Client>>) -> Result<(), JsValue> {
    let Some(panel) = shared.borrow().document.get_element_by_id("spectator") else {
        return Ok(());
    };
    let (target, source) = (shared.clone(), panel.clone());
    let callback = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
        // The browser reads the number: Rust's own reader is 15 KB of the client.
        let number = |name: &str| {
            Some(js_sys::parse_float(&source.get_attribute(name)?)).filter(|n| n.is_finite())
        };
        let client = &mut *target.borrow_mut();
        client.watching.follow = number("data-x").zip(number("data-y")).map(|(x, y)| Follow {
            unit: number("data-unit").map(|id| EntityId(id as u32)),
            at: [x, y],
            left: None,
        });
        let player = number("data-player").map(|id| PlayerId(id as u16));
        let own_view = event.type_() == "choose";
        if let Some(player) = player
            && client.watching.spectator
            && (own_view || client.watching.player != Some(player))
        {
            client.watching.player = Some(player);
            client.village.animal_sightings = Default::default();
            client.village.relic_sightings = Default::default();
            send(client, &GameplayClientMessage::Watch { player });
            if own_view {
                client.watching.everything = false;
                ask(client);
            }
            show_anew(client);
        }
    });
    for name in ["watch", "choose"] {
        panel.add_event_listener_with_callback(name, callback.as_ref().unchecked_ref())?;
    }
    callback.forget();
    Ok(())
}

/// One frame of following: the camera glides after the army until a hand
/// moves it.
pub(super) fn follow(client: &mut Client, delta_ms: f64) {
    let center = client.camera.center;
    let Some(follow) = &mut client.watching.follow else {
        return;
    };
    if follow.left.is_some_and(|left| left != center) {
        client.watching.follow = None;
        if let Some(panel) = client.document.get_element_by_id("spectator") {
            let _ = panel.remove_attribute("data-unit");
            let _ = panel.set_attribute("data-following", "false");
        }
        return;
    }
    let seen = follow.unit.and_then(|id| client.units.get(&id));
    let at = seen.map_or(follow.at, |unit| client.presentation.position(*unit));
    let next = glide(center, at, delta_ms);
    super::map::center_on_world(client, next);
    if let Some(follow) = &mut client.watching.follow {
        follow.left = Some(client.camera.center);
    }
}

fn glide(from: [f64; 2], to: [f64; 2], delta_ms: f64) -> [f64; 2] {
    let way = [to[0] - from[0], to[1] - from[1]];
    if way[0].abs().max(way[1].abs()) > JUMP {
        return to;
    }
    let part = (CATCH_UP * delta_ms / 1000.0).clamp(0.0, 1.0);
    [from[0] + way[0] * part, from[1] + way[1] * part]
}

#[path = "everything/tests.rs"]
#[cfg(test)]
mod tests;
