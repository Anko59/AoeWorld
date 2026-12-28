use super::{Session, Slot};
use aoe_core::PlayerId;
use aoe_protocol::{
    AllianceOffer, AlliedFlare, AlliedMarket, DiplomacySeat, DiplomacyView, GameplayServerMessage,
    ScoreboardSeat,
};
use aoe_simulation::{DiplomaticStance, GameWorld};
use std::collections::BTreeSet;

pub(super) mod scores;

#[cfg(test)]
mod tests;

pub(super) fn view(
    world: &GameWorld,
    slots: &[Slot],
    viewer: PlayerId,
    revision: u64,
    ai: bool,
    scores: Option<&scores::Scores>,
) -> Option<DiplomacyView> {
    let seat = |player, name| DiplomacySeat {
        player,
        name,
        truce_seconds: world.truce_until(viewer, player).map_or(0, |end| {
            (end - world.tick().0)
                .div_ceil(u64::from(world.config().tick_hz.max(1)))
                .min(u64::from(u32::MAX)) as u32
        }),
        stance: world.diplomatic_stance(viewer, player),
        offer: if world.offered_alliance(player, viewer) && (!ai || !world.at_war(player, viewer)) {
            AllianceOffer::Received
        } else if !ai && world.offered_alliance(viewer, player) {
            AllianceOffer::Sent
        } else {
            AllianceOffer::None
        },
    };
    let mut seats = if ai {
        // The AI needs only its non-default relationships and proposals.
        world
            .diplomatic_overrides(viewer)
            .filter(|&(_, stance)| stance != DiplomaticStance::Enemy)
            .map(|(player, _)| player)
            .chain(world.alliance_requests(viewer))
            .chain(world.truce_partners(viewer))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|player| seat(player, None))
            .filter(|entry| {
                entry.stance != DiplomaticStance::Enemy
                    || entry.offer != AllianceOffer::None
                    || entry.truce_seconds > 0
            })
            .collect::<Vec<_>>()
    } else {
        slots
            .iter()
            .map(|slot| seat(slot.player, slot.name.clone()))
            .collect::<Vec<_>>()
    };
    let offers: Vec<_> = world.open_deals(viewer).collect();
    let seats_listed =
        world
            .listed_seats(viewer)
            .map(|(player, seats)| aoe_protocol::ListedSeats {
                player,
                seats: seats.to_vec(),
            });
    let log = world.diplomacy_log(viewer);
    let defeated = world.defeated(viewer);
    let crown = world.crown_state(viewer);
    let allied_victory = world.allied_victory(viewer);
    let mut flares: Vec<_> = world
        .allied_flares(viewer)
        .map(|(player, tile, expires_at)| AlliedFlare {
            player,
            tile,
            expires_at,
        })
        .collect();
    let chat: Vec<_> = world.match_chat_log(viewer).cloned().collect();
    let met = world.met_realms(viewer);
    if seats.is_empty()
        && met.is_empty()
        && log.is_empty()
        && offers.is_empty()
        && seats_listed.is_none()
        && !defeated
        && crown.is_none()
        && flares.is_empty()
        && chat.is_empty()
        && !allied_victory
    {
        return None;
    }
    seats.sort_unstable_by_key(|seat| seat.player);
    let mut markets: Vec<_> = world
        .allied_trade_positions(viewer)
        .map(|(player, kind, tile)| AlliedMarket {
            player,
            tile,
            kind: aoe_protocol::BuildingKind::from_code(kind as u8)
                .unwrap_or(aoe_protocol::BuildingKind::Market),
        })
        .collect();
    markets.sort_unstable();
    markets.dedup();
    flares.sort_unstable_by_key(|flare| flare.player);
    Some(DiplomacyView {
        met,
        revision,
        viewer,
        seats,
        markets,
        log: log.to_vec(),
        defeated,
        crown,
        allied_victory,
        offers,
        seats_listed,
        scoreboard: scores.map_or_else(Vec::new, |scores| seats_scores(world, viewer, scores)),
        flares,
        chat,
        tribute_market: (!ai).then(|| world.tribute_market(viewer)).flatten(),
        tribute_fee_permyriad: if ai {
            0
        } else {
            aoe_simulation::tribute_fee_permyriad(
                world.player_economy(viewer).map_or(0, |p| p.researched),
            )
        },
    })
}

pub(super) fn message(
    session: &Session,
    revision: u64,
    view: Option<&DiplomacyView>,
) -> Option<GameplayServerMessage> {
    if session.resident_diplomacy.as_ref() == view {
        return None;
    }
    Some(replacement(session.viewer, revision, view))
}

pub(super) fn replacement(
    viewer: PlayerId,
    revision: u64,
    view: Option<&DiplomacyView>,
) -> GameplayServerMessage {
    GameplayServerMessage::Diplomacy(view.cloned().unwrap_or(DiplomacyView {
        revision,
        viewer,
        ..DiplomacyView::default()
    }))
}

fn seats_scores(
    world: &GameWorld,
    viewer: PlayerId,
    scores: &scores::Scores,
) -> Vec<ScoreboardSeat> {
    scores
        .points
        .iter()
        .map(|(&player, &points)| ScoreboardSeat {
            player,
            team: scores.teams[&player],
            toward_viewer: world.diplomatic_stance(player, viewer),
            surrendered: world.defeated(player),
            points,
        })
        .collect()
}
