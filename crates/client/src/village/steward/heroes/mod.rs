//! Cards of the field heroes that follow the Abbot's (#1972): each role shows its own panel
//! only while one hero of that role is the whole selection, so the panels never share a row.
use super::*;
use aoe_protocol::HeroCard;

mod ranger;

/// The selected own hero of `kind` and its card, when it is the whole selection.
fn selected_card(client: &Client, kind: UnitKind) -> Option<(EntityId, HeroCard)> {
    let player = owner(client);
    let mut ids = client.selected.units.iter();
    let (Some(&id), None) = (ids.next(), ids.next()) else {
        return None;
    };
    client
        .units
        .get(&id)
        .filter(|u| u.player == player && u.kind == kind && u.hp > 0)?;
    let card = client
        .village
        .players
        .iter()
        .find(|p| p.player == player)?
        .field_heroes
        .iter()
        .find(|hero| hero.id == id)?
        .card;
    Some((id, card))
}

pub(super) fn present(client: &Client) {
    ranger::present(client);
}

pub(super) fn hide() {
    ranger::hide();
}

/// Codes 11 to 13 are the Ranger's orders.
pub(super) fn order(client: &mut Client, code: u32, place: Option<aoe_core::WorldPosition>) {
    ranger::order(client, code, place);
}
