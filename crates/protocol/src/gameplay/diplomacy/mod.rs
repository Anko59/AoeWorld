mod deals;
use super::economy::{MAX_ECONOMY_PLAYERS, MAX_RETAINED_BUILDINGS, bounded};
use aoe_core::{EntityId, PlayerId, TileCoord};
pub use deals::*;
use serde::{Deserialize, Deserializer, Serialize};
use std::borrow::Cow;

pub use aoe_core::{
    DiplomacyEntry, DiplomacyMessage, DiplomacyNotice, DiplomaticStance, MAX_DIPLOMACY_LOG,
    MAX_MATCH_CHAT, MatchChatAudience, MatchChatBody, MatchChatEntry,
};

pub const MAX_DIPLOMACY_NAME: usize = 96;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum AllianceOffer {
    #[default]
    None,
    Sent,
    Received,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DiplomacySeat {
    pub player: PlayerId,
    #[serde(deserialize_with = "bounded_name")]
    pub name: Option<String>,
    pub stance: DiplomaticStance,
    pub offer: AllianceOffer,
    pub truce_seconds: u32,
}

/// Market or Dock location only. No entity ID, building state or fog data.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct AlliedMarket {
    pub player: PlayerId,
    pub tile: TileCoord,
    pub kind: super::economy::BuildingKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AlliedFlare {
    pub player: PlayerId,
    pub tile: TileCoord,
    pub expires_at: u64,
}

/// A public score and the seat's membership of an alliance network.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ScoreboardSeat {
    pub player: PlayerId,
    pub team: PlayerId,
    pub toward_viewer: DiplomaticStance,
    pub surrendered: bool,
    /// Military, economy, technology, society. Total is their sum.
    pub points: [u32; 4],
}

#[derive(Clone, Default, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DiplomacyView {
    pub revision: u64,
    pub viewer: PlayerId,
    #[serde(deserialize_with = "bounded_seats")]
    pub seats: Vec<DiplomacySeat>,
    #[serde(deserialize_with = "bounded_markets")]
    pub markets: Vec<AlliedMarket>,
    pub tribute_market: Option<EntityId>,
    pub tribute_fee_permyriad: u16,
    #[serde(deserialize_with = "bounded_log")]
    pub log: Vec<DiplomacyEntry>,
    pub defeated: bool,
    #[serde(deserialize_with = "bounded_scoreboard")]
    pub scoreboard: Vec<ScoreboardSeat>,
    #[serde(deserialize_with = "bounded_flares")]
    pub flares: Vec<AlliedFlare>,
    #[serde(deserialize_with = "bounded_chat")]
    pub chat: Vec<MatchChatEntry>,
    pub allied_victory: bool,
    #[serde(deserialize_with = "deals::bounded_offers")]
    pub offers: Vec<OpenDeal>,
    pub seats_listed: Option<ListedSeats>,
    pub crown: Option<aoe_core::CrownState>,
    /// Direct contacts in first-meeting order, excluding the viewer.
    #[serde(deserialize_with = "bounded_met")]
    pub met: Vec<PlayerId>,
}

impl DiplomacyView {
    pub fn has_met(&self, player: PlayerId) -> bool {
        player == self.viewer || self.met.contains(&player)
    }

    pub fn stance(&self, player: PlayerId) -> DiplomaticStance {
        if player == self.viewer {
            return DiplomaticStance::Ally;
        }
        self.seat(player)
            .map_or(DiplomaticStance::Enemy, |seat| seat.stance)
    }

    fn seat(&self, player: PlayerId) -> Option<&DiplomacySeat> {
        self.seats
            .binary_search_by_key(&player, |seat| seat.player)
            .ok()
            .map(|at| &self.seats[at])
    }

    pub(super) fn valid(&self) -> bool {
        self.revision > 0
            && self.met.len() <= MAX_ECONOMY_PLAYERS
            && !self.met.contains(&self.viewer)
            && self
                .met
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.met.len()
            && self.valid_deals()
            && self.tribute_fee_permyriad <= 10_000
            && self.log.len() <= MAX_DIPLOMACY_LOG
            && self.log.windows(2).all(|pair| pair[0].id < pair[1].id)
            && self.log.iter().all(|entry| {
                entry.id != 0
                    && entry.from != entry.to
                    && (entry.from == self.viewer || entry.to == self.viewer)
                    && entry.valid_message()
            })
            && self.crown.is_none_or(|crown| {
                !self.defeated
                    && match crown {
                        aoe_core::CrownState::Seated { king, capital } => king != capital,
                        aoe_core::CrownState::Away { exile_at, .. } => exile_at > 0,
                    }
            })
            && self.seats.len() <= MAX_ECONOMY_PLAYERS
            && (self.scoreboard.is_empty()
                || (self.scoreboard.len() == self.seats.len()
                    && self
                        .scoreboard
                        .iter()
                        .zip(&self.seats)
                        .all(|(score, seat)| {
                            score.player == seat.player
                                && self.seat(score.team).is_some()
                                && (score.player != self.viewer
                                    || score.toward_viewer == DiplomaticStance::Ally)
                        })))
            && self.markets.len() <= MAX_RETAINED_BUILDINGS
            && self
                .seats
                .windows(2)
                .all(|pair| pair[0].player < pair[1].player)
            && self.seats.iter().all(|seat| {
                seat.name.as_deref().is_none_or(valid_diplomacy_name)
                    && (seat.player != self.viewer
                        || (seat.stance == DiplomaticStance::Ally && seat.truce_seconds == 0))
                    && (seat.stance != DiplomaticStance::Ally || seat.offer == AllianceOffer::None)
            })
            && self.markets.windows(2).all(|pair| pair[0] < pair[1])
            && self.markets.iter().all(|market| {
                market.player != self.viewer
                    && market.tile.x >= 0
                    && market.tile.y >= 0
                    && self.seat(market.player).is_some_and(|seat| {
                        seat.stance == DiplomaticStance::Ally || seat.truce_seconds > 0
                    })
            })
            && self.flares.len() <= MAX_ECONOMY_PLAYERS
            && self
                .flares
                .windows(2)
                .all(|pair| pair[0].player < pair[1].player)
            && self.flares.iter().all(|flare| {
                flare.tile.x >= 0
                    && flare.tile.y >= 0
                    && flare.expires_at > 0
                    && self.stance(flare.player) == DiplomaticStance::Ally
            })
            && self.chat.len() <= MAX_MATCH_CHAT
            && self.chat.windows(2).all(|pair| pair[0].id < pair[1].id)
            && self.chat.iter().all(|entry| entry.valid_for(self.viewer))
    }
}

pub fn valid_diplomacy_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= MAX_DIPLOMACY_NAME
        && !name.chars().any(char::is_control)
}

fn bounded_name<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let name = Option::<Cow<'de, str>>::deserialize(d)?;
    if name
        .as_deref()
        .is_some_and(|name| !valid_diplomacy_name(name))
    {
        return Err(serde::de::Error::custom("invalid seat name"));
    }
    Ok(name.map(Cow::into_owned))
}

fn bounded_met<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<PlayerId>, D::Error> {
    bounded::<D, _, MAX_ECONOMY_PLAYERS>(d)
}

fn bounded_seats<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<DiplomacySeat>, D::Error> {
    bounded::<D, _, MAX_ECONOMY_PLAYERS>(d)
}

fn bounded_markets<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<AlliedMarket>, D::Error> {
    bounded::<D, _, MAX_RETAINED_BUILDINGS>(d)
}

fn bounded_log<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<DiplomacyEntry>, D::Error> {
    bounded::<D, _, MAX_DIPLOMACY_LOG>(d)
}

fn bounded_scoreboard<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<ScoreboardSeat>, D::Error> {
    bounded::<D, _, MAX_ECONOMY_PLAYERS>(d)
}

fn bounded_flares<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<AlliedFlare>, D::Error> {
    bounded::<D, _, MAX_ECONOMY_PLAYERS>(d)
}

fn bounded_chat<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<MatchChatEntry>, D::Error> {
    bounded::<D, _, MAX_MATCH_CHAT>(d)
}
