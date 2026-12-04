use super::*;
use aoe_core::{PlayerId, Tick};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The DE 200-year countdown, five game seconds per year.
pub const RELIC_VICTORY_SECONDS: u64 = 1_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RelicVictory {
    Holding { player: PlayerId, deadline: Tick },
    Won(PlayerId),
}

impl GameWorld {
    pub fn enable_relic_victory(&mut self) {
        self.relics.victory_enabled = true;
        self.update_relic_victory();
    }

    pub fn relic_victory(&self) -> Option<RelicVictory> {
        self.relics.victory
    }

    pub fn relic_winner(&self) -> Option<PlayerId> {
        match self.relics.victory {
            Some(RelicVictory::Won(player)) => Some(player),
            _ => None,
        }
    }

    pub fn set_allied_victory(
        &mut self,
        player: PlayerId,
        enabled: bool,
    ) -> Result<(), crate::EconomyError> {
        if self.surrendered_to(player).is_some() || !self.economy.players.contains_key(&player) {
            return Err(crate::EconomyError::InvalidDiplomaticSeat);
        }
        let changed = if enabled {
            self.relics.allied_victory.insert(player)
        } else {
            self.relics.allied_victory.remove(&player)
        };
        if changed {
            self.update_relic_victory();
        }
        Ok(())
    }

    pub fn allied_victory(&self, player: PlayerId) -> bool {
        self.surrendered_to(player).is_none() && self.relics.allied_victory.contains(&player)
    }

    fn share_victory(&self, a: PlayerId, b: PlayerId) -> bool {
        self.allied_victory(a)
            && self.allied_victory(b)
            && self.allied_seats(a, b)
            && self.allied_seats(b, a)
    }

    /// The seats eligible to share the current countdown or completed victory.
    pub fn relic_victors(&self) -> &[PlayerId] {
        &self.relics.victors
    }

    pub fn allied_relic_victories(&self) -> u64 {
        u64::from(self.relic_winner().is_some() && self.relics.victors.len() > 1)
    }

    pub(in crate::game_world) fn update_relic_victory(&mut self) {
        if !self.relics.victory_enabled || self.relic_winner().is_some() {
            return;
        }
        let Some((leader, victors)) = self.relic_victory_contenders() else {
            self.relics.victory = None;
            self.relics.victors.clear();
            return;
        };
        self.relics.victors = victors;
        if matches!(self.relics.victory, Some(RelicVictory::Holding { player, .. }) if player == leader)
        {
            return;
        }
        self.relics.victory = Some(RelicVictory::Holding {
            player: leader,
            deadline: Tick(
                self.tick
                    .0
                    .saturating_add(RELIC_VICTORY_SECONDS * u64::from(self.config.tick_hz)),
            ),
        });
    }

    fn relic_victory_contenders(&self) -> Option<(PlayerId, Vec<PlayerId>)> {
        if !self.relics.ground.is_empty() || !self.relics.carriers.is_empty() {
            return None;
        }
        let holders: BTreeSet<_> = self
            .relics
            .stored
            .keys()
            .map(|id| {
                self.economy
                    .buildings
                    .get(id)
                    .map(|building| building.player)
            })
            .collect::<Option<_>>()?;
        let &leader = holders.first()?;
        if !holders.iter().all(|&seat| {
            holders
                .iter()
                .all(|&other| seat == other || self.share_victory(seat, other))
        }) {
            return None;
        }
        let mut victors = vec![leader];
        if self.allied_victory(leader) {
            victors.extend(self.diplomatic_overrides(leader).filter_map(|(seat, _)| {
                holders
                    .iter()
                    .all(|&holder| seat == holder || self.share_victory(seat, holder))
                    .then_some(seat)
            }));
            victors.sort_unstable();
        }
        Some((leader, victors))
    }

    pub(in crate::game_world) fn advance_relic_victory(&mut self) {
        if let Some(RelicVictory::Holding { player, deadline }) = self.relics.victory
            && self.tick.0 >= deadline.0
        {
            self.relics.victory = Some(RelicVictory::Won(player));
        }
    }
}
