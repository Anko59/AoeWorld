//! The Ranger (#1972, docs/hierarchy/spec.md sections 3 and 4): a field hero trained at a
//! Stable. It leads a crew of about eight scouts, which are never units of its own: the crew
//! is a set of ids the Ranger adopts from idle scouts near it. It sweeps a region (the scouts
//! walk a ring around it) or watches a place (the scouts stand posts around it) and reports
//! the enemy units its crew sees on its card. A player's order replaces its intent and is held
//! by the King until released. Its death frees its scouts; one that is exploring carries on. A
//! scout the player orders leaves the crew and is not adopted again.
use crate::GameWorld;
use crate::game_world::{IdList, IdMap};
use aoe_core::{EntityId, PlayerId, TileCoord};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod decide;
mod hash;
mod orders;
mod patrol;
mod watch;
pub(crate) use patrol::Patrol;
mod status;
pub use orders::RangerOrder;
pub use status::RangerStatus;

/// Design capacity of one Ranger (spec section 3), not a performance cap.
pub const RANGER_CREW: usize = 8;
const PERIOD_SECONDS: u64 = 2;
/// Idle scouts this near a Ranger may join its crew.
const ADOPT_TILES: i32 = 24;
/// Crew scouts idle farther than this from the Ranger walk back to it.
const KEEP_TILES: i32 = 6;
/// Radius of the ring the crew walks on a sweep.
const SWEEP_TILES: i32 = 18;
/// Radius of the posts the crew stands on while watching.
const WATCH_TILES: i32 = 5;
/// How far a crew member sees for the card's sightings.
const SIGHT_TILES: i32 = 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RangerGoal {
    /// Walk the crew around a place to find what is there.
    Sweep(TileCoord),
    /// Stand the crew on posts around a place.
    Watch(TileCoord),
}

impl RangerGoal {
    pub(crate) fn place(self) -> TileCoord {
        match self {
            Self::Sweep(at) | Self::Watch(at) => at,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Ranger {
    pub(crate) player: PlayerId,
    pub(crate) crew: IdList,
    pub(crate) patrol: Patrol,
    /// `None` is the Ranger's own judgement: it keeps its scouts near it.
    pub(crate) goal: Option<RangerGoal>,
    pub(crate) held_by_king: bool,
    /// Enemy units the crew sees now; derived, kept to notice a change.
    pub(crate) sighted: u8,
    /// Where the crew last saw an enemy; derived, so a restore starts without one.
    pub(crate) last_sighting: Option<TileCoord>,
}

#[derive(Debug, Default)]
pub(crate) struct Manager {
    pub(crate) records: crate::game_world::changes::Reports<Ranger>,
    /// Scout to its Ranger; derived from the crews, so a restore rebuilds it by adoption.
    pub(crate) crewed: IdMap<EntityId>,
    /// Each player's Rangers, so a card list does not scan every seat's.
    pub(crate) by_player: BTreeMap<PlayerId, IdList>,
    /// Rangers just restored from a save: their next turn takes back the
    /// scouts near them that are still walking or exploring.
    pub(crate) restored: std::collections::BTreeSet<EntityId>,
    /// Crew scouts the player ordered away: no Ranger takes them again.
    pub(crate) released: std::collections::BTreeSet<EntityId>,
    pub(crate) spy_posts: u64,
    /// Items the Rangers' decisions looked at, cumulative (benchmark row).
    pub(crate) work: u64,
}

#[cfg(test)]
#[path = "tests/patrol.rs"]
mod patrol_tests;
#[cfg(test)]
mod tests;

pub(super) fn distance(a: TileCoord, b: TileCoord) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

impl GameWorld {
    pub(crate) fn register_ranger(&mut self, id: EntityId, player: PlayerId) {
        self.economy
            .rangers
            .by_player
            .entry(player)
            .or_default()
            .insert(id);
        self.economy.rangers.records.insert(
            id,
            Ranger {
                player,
                crew: IdList::new(),
                patrol: Patrol::default(),
                goal: None,
                held_by_king: false,
                sighted: 0,
                last_sighting: None,
            },
        );
    }

    /// The Ranger died: its scouts keep what they were doing and are free again.
    pub(crate) fn forget_ranger(&mut self, id: EntityId) {
        if let Some(ranger) = self.economy.rangers.records.remove(&id) {
            if let Some(own) = self.economy.rangers.by_player.get_mut(&ranger.player) {
                own.remove(&id);
            }
            for agent in ranger.patrol.agents.iter().flatten() {
                self.economy.rangers.crewed.remove(&agent.id);
            }
            for scout in ranger.crew {
                self.economy.rangers.crewed.remove(&scout);
            }
        }
    }

    /// A player's orders take scouts and Spies out of their crews.
    pub fn release_ranger_scouts(&mut self, player: PlayerId, ids: &[EntityId]) {
        for &id in ids {
            let Some(ranger) = self.ranger_of(id) else {
                continue;
            };
            if let Some(record) = self.economy.rangers.records.get_mut(&ranger)
                && record.player == player
            {
                record.crew.remove(&id);
                record.patrol.remove(id);
                self.economy.rangers.crewed.remove(&id);
                self.economy.rangers.released.insert(id);
            }
        }
    }

    /// The Ranger a scout or Spy serves, if any.
    pub fn ranger_of(&self, scout: EntityId) -> Option<EntityId> {
        self.economy.rangers.crewed.get(&scout).copied()
    }

    /// Where a crew member explores: its place in the crew gives it a compass
    /// direction from its Ranger.
    pub(in crate::game_world) fn ranger_side(
        &self,
        scout: EntityId,
    ) -> Option<(TileCoord, (i32, i32))> {
        let ranger = self.ranger_of(scout)?;
        let crew = &self.economy.rangers.records.get(&ranger)?.crew;
        let index = crew.iter().position(|&member| member == scout)?;
        let from = self.unit(ranger)?.position.tile_floor();
        Some((from, decide::RING[index % decide::RING.len()]))
    }

    /// Items the Rangers' decisions looked at, cumulative.
    pub fn ranger_work(&self) -> u64 {
        self.economy.rangers.work
    }
}
