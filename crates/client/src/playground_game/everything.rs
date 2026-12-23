//! "See the whole map": this connection alone sees the live world without fog.
//! The game goes on unchanged for every other seat (server: `see_everything`).
use super::*;

/// The menu button: shows everything, or the player's own view again.
pub(crate) fn toggle(client: &mut Client) {
    client.see_everything = !client.see_everything;
    ask(client);
    // The answer comes with the next view, also while the match is paused.
    subscription::reset(client);
    subscribe(client);
}

/// A new connection starts with the player's own view.
pub(super) fn resume(client: &mut Client) {
    if client.see_everything {
        ask(client);
    }
}

fn ask(client: &mut Client) {
    let on = client.see_everything;
    if let Ok(bytes) = encode_gameplay_client(&GameplayClientMessage::SeeEverything { on }) {
        let _ = network::send(client, &bytes);
    }
    label(client);
}

/// The server refused (another person plays too): the button tells the truth
/// again and the wish is not repeated on the next connection.
pub(super) fn answered(client: &mut Client, code: u16) {
    if code == 403 && client.see_everything {
        client.see_everything = false;
        label(client);
    }
}

fn label(client: &Client) {
    let on = client.see_everything;
    if let Some(button) = client.document.get_element_by_id("see-everything") {
        let _ = button.set_attribute("aria-pressed", if on { "true" } else { "false" });
        button.set_text_content(Some(if on {
            "Show my own view"
        } else {
            "See the whole map"
        }));
    }
}
