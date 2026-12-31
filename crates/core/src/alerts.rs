//! Hierarchy alerts: typed events about a manager, a town, a trader or an order, each with a place to
//! jump to. They are derived from simulation events, sent to the owning player only and never
//! read back by the simulation, so they cannot change a replay.
use crate::{EntityId, Tick, TileCoord};
use serde::{Deserialize, Deserializer, Serialize};
use std::borrow::Cow;

pub(crate) mod governor;

/// Alerts one player keeps: the newest, oldest dropped first.
pub const MAX_HIERARCHY_ALERTS: usize = 32;
pub const MAX_ALERT_TEXT_BYTES: usize = 200;
/// A manager's `manager_attacked` is raised at most once in this many game seconds.
pub const ALERT_DEBOUNCE_SECONDS: u64 = 30;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AlertUrgency {
    Urgent,
    Important,
    Report,
}

/// Appended variants only: the discriminant is the wire value.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum AlertKind {
    /// A Captain, Admiral or Governor's force is engaged.
    ManagerAttacked,
    ManagerKilled,
    /// A completed Town Center was captured or destroyed.
    TownLost,
    /// A province's Governor died or left.
    ProvinceUngoverned,
    /// An order the King gave was carried out.
    OrderDone,
    /// An order could not be carried out; the text says why.
    OrderRefused,
    SeatCaptured,
    KingKilled,
    KingdomTaken,
    /// A Trade Cart or Cog has no Market or Dock of a friend to trade with.
    TraderWaits,
    /// A manager's own work has waited for a while; the text says for what.
    ManagerWaits,
    /// A Ranger saw a force setting out towards home.
    ArmyApproaching,
    /// The food is gone: soldiers will soon leave.
    ArmyHungry,
}

impl AlertKind {
    pub const fn urgency(self) -> AlertUrgency {
        match self {
            Self::ManagerAttacked
            | Self::ManagerKilled
            | Self::TownLost
            | Self::SeatCaptured
            | Self::KingKilled
            | Self::KingdomTaken => AlertUrgency::Urgent,
            Self::ProvinceUngoverned | Self::ArmyApproaching | Self::ArmyHungry => {
                AlertUrgency::Important
            }
            Self::OrderDone | Self::OrderRefused | Self::TraderWaits | Self::ManagerWaits => {
                AlertUrgency::Report
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AlertRole {
    Captain,
    Admiral,
    Governor,
    Vassal,
    Abbot,
    Ranger,
    Merchant,
    Chancellor,
    Marshal,
    HighAdmiral,
    Spymaster,
    HighChaplain,
    MasterOfCoin,
    Steward,
    General,
}

impl AlertRole {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Steward => "Steward",
            Self::Captain => "Captain",
            Self::General => "General",
            Self::Admiral => "Admiral",
            Self::Governor => "Governor",
            Self::Vassal => "Vassal",
            Self::Abbot => "Abbot",
            Self::Ranger => "Ranger",
            Self::Merchant => "Merchant",
            Self::Chancellor => "Chancellor",
            Self::Marshal => "Marshal",
            Self::HighAdmiral => "High Admiral",
            Self::Spymaster => "Spymaster",
            Self::HighChaplain => "High Chaplain",
            Self::MasterOfCoin => "Master of Coin",
        }
    }

    /// What the civilisation named `civ` calls this role (the generic name when unknown).
    pub fn title_in(self, civ: Option<&str>) -> &'static str {
        crate::manager_title(civ, self.title()).unwrap_or(self.title())
    }

    /// Where a dead manager of this role is trained again.
    pub const fn retrained_at(self) -> &'static str {
        match self {
            Self::General | Self::Captain | Self::Governor | Self::Vassal => "a Castle",
            Self::Steward => "a Town Center",
            Self::Admiral => "a Dock",
            Self::Abbot => "a Monastery",
            Self::Ranger => "a Stable",
            Self::Merchant => "a Market",
            Self::Chancellor
            | Self::Marshal
            | Self::HighAdmiral
            | Self::Spymaster
            | Self::HighChaplain
            | Self::MasterOfCoin => "the Palace",
        }
    }
}

/// Where to jump to: a tile, and the province it lies in when there is an atlas.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AlertPlace {
    pub tile: TileCoord,
    pub province: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct HierarchyAlert {
    /// Per player, rising: a client that has seen an id has seen the alert.
    pub id: u64,
    pub kind: AlertKind,
    pub urgency: AlertUrgency,
    pub tick: Tick,
    /// The manager, or the building for `TownLost`.
    pub subject: Option<EntityId>,
    pub role: Option<AlertRole>,
    pub place: AlertPlace,
    /// Built from names, never coordinates.
    #[serde(deserialize_with = "bounded_text")]
    pub text: String,
}

impl HierarchyAlert {
    pub fn valid(&self) -> bool {
        self.id > 0
            && self.urgency == self.kind.urgency()
            && valid_text(&self.text)
            && self.place.tile.x >= 0
            && self.place.tile.y >= 0
    }
}

/// The alerts a client has not seen (ids above `seen`) that one frame may carry: the newest.
pub fn unseen(log: &[HierarchyAlert], seen: u64) -> Vec<HierarchyAlert> {
    let mut fresh: Vec<_> = log
        .iter()
        .rev()
        .take_while(|alert| alert.id > seen)
        .take(MAX_HIERARCHY_ALERTS)
        .cloned()
        .collect();
    fresh.reverse();
    fresh
}

pub fn valid_text(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_ALERT_TEXT_BYTES
        && text.trim() == text
        && !text.chars().any(char::is_control)
}

fn bounded_text<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let text = Cow::<str>::deserialize(d)?;
    if !valid_text(&text) {
        return Err(serde::de::Error::custom("invalid alert text"));
    }
    Ok(text.into_owned())
}
