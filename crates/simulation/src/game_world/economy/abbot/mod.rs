//! The Abbot (#1972, docs/hierarchy/spec.md sections 3 and 4): a field hero trained at a
//! Monastery. It leads a crew of about ten monks, which are never units of its own: the crew
//! is a set of ids the Abbot adopts from idle monks near it. It either follows a General so
//! the crew heals the army, or serves a town by sending the crew for relics and into a
//! Monastery the monks can walk to. A player's order replaces its intent and is held by the
//! King until released. Its death leaves the monks where they stand.
use crate::GameWorld;
use aoe_core::{EntityId, PlayerId, TileCoord};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod decide;
mod hash;
mod orders;
mod status;
pub use orders::AbbotOrder;
pub use status::AbbotStatus;

/// Design capacity of one Abbot (spec section 3), not a performance cap.
pub const ABBOT_CREW: usize = 10;
const PERIOD_SECONDS: u64 = 2;
/// Idle monks this near an Abbot may join its crew.
const ADOPT_TILES: i32 = 24;
/// Crew monks idle farther than this from their Abbot walk back to it.
const KEEP_TILES: i32 = 6;
/// Relics this near the Abbot are the crew's to fetch.
const RELIC_TILES: i32 = 48;
/// A monk this far from its Abbot, carrying nothing, was ordered away by the player.
const LEASH_TILES: i32 = RELIC_TILES + 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AbbotGoal {
    /// Follow a General so the crew heals its army.
    General(EntityId),
    /// Stand in a town and fetch relics for its Monastery.
    Town(TileCoord),
    /// Fetch relics around where the Abbot stands.
    Relics,
}

#[derive(Clone, Debug)]
pub(crate) struct Abbot {
    pub(crate) player: PlayerId,
    pub(crate) crew: BTreeSet<EntityId>,
    /// `None` is the Abbot's own judgement: it fetches relics where it stands.
    pub(crate) goal: Option<AbbotGoal>,
    pub(crate) held_by_king: bool,
    /// Monks of the crew holding a relic; derived, kept to notice a change.
    pub(crate) carrying: u8,
}

#[derive(Debug, Default)]
pub(crate) struct Manager {
    pub(crate) records: crate::game_world::changes::Reports<Abbot>,
    /// Monk to its Abbot; derived from the crews, so a restore rebuilds it by adoption.
    pub(crate) crewed: BTreeMap<EntityId, EntityId>,
    /// Each player's Abbots, so a card list does not scan every seat's.
    pub(crate) by_player: BTreeMap<PlayerId, BTreeSet<EntityId>>,
    /// Items the Abbots' decisions looked at, cumulative (benchmark row).
    pub(crate) work: u64,
}

#[cfg(test)]
mod tests;

pub(super) fn distance(a: TileCoord, b: TileCoord) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

impl GameWorld {
    pub(crate) fn register_abbot(&mut self, id: EntityId, player: PlayerId) {
        self.economy
            .abbots
            .by_player
            .entry(player)
            .or_default()
            .insert(id);
        self.economy.abbots.records.insert(
            id,
            Abbot {
                player,
                crew: BTreeSet::new(),
                goal: None,
                held_by_king: false,
                carrying: 0,
            },
        );
    }

    /// The Abbot died: its monks keep what they were doing and are free again.
    pub(crate) fn forget_abbot(&mut self, id: EntityId) {
        if let Some(abbot) = self.economy.abbots.records.remove(&id) {
            if let Some(own) = self.economy.abbots.by_player.get_mut(&abbot.player) {
                own.remove(&id);
            }
            for monk in abbot.crew {
                self.economy.abbots.crewed.remove(&monk);
            }
        }
    }

    /// The Abbot a monk serves, if any.
    pub fn abbot_of(&self, monk: EntityId) -> Option<EntityId> {
        self.economy.abbots.crewed.get(&monk).copied()
    }

    /// Items the Abbots' decisions looked at, cumulative.
    pub fn abbot_work(&self) -> u64 {
        self.economy.abbots.work
    }
}
