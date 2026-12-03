use super::*;
use crate::GameWorldError;
use serde::{Deserialize, Serialize};

const FLARE_SECONDS: u64 = 3;

#[derive(Debug, Default)]
pub(super) struct Flares {
    latest_expiry: u64,
    by_sender: BTreeMap<PlayerId, Flare>,
    sent: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Flare {
    tile: TileCoord,
    expires_at: u64,
    allies: BTreeSet<PlayerId>,
}

/// Only live signals and their original audience are kept in saves.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedFlares(BTreeMap<PlayerId, Flare>);

impl SavedFlares {
    pub(crate) fn valid(
        &self,
        players: &BTreeSet<PlayerId>,
        width: i32,
        height: i32,
        now: u64,
        tick_hz: u32,
    ) -> bool {
        let latest = now.saturating_add(FLARE_SECONDS * u64::from(tick_hz));
        self.0.iter().all(|(sender, flare)| {
            players.contains(sender)
                && !flare.allies.contains(sender)
                && flare.allies.is_subset(players)
                && (0..width).contains(&flare.tile.x)
                && (0..height).contains(&flare.tile.y)
                && flare.expires_at > now
                && flare.expires_at <= latest
        })
    }

    pub(crate) fn retime(&mut self, at: impl Fn(u64) -> u64, now: u64) {
        for flare in self.0.values_mut() {
            flare.expires_at = at(flare.expires_at).max(now.saturating_add(1));
        }
    }
}

impl Flares {
    pub(super) fn snapshot(&self, now: u64) -> SavedFlares {
        if self.latest_expiry <= now {
            return SavedFlares::default();
        }
        SavedFlares(
            self.by_sender
                .iter()
                .filter(|(_, flare)| flare.expires_at > now)
                .map(|(&sender, flare)| (sender, flare.clone()))
                .collect(),
        )
    }

    pub(super) fn restored(saved: SavedFlares) -> Self {
        Self {
            latest_expiry: saved
                .0
                .values()
                .map(|flare| flare.expires_at)
                .max()
                .unwrap_or(0),
            by_sender: saved.0,
            sent: 0,
        }
    }

    pub(super) fn hash(&self, now: u64, hash: &mut blake3::Hasher) {
        if self.latest_expiry <= now {
            return;
        }
        hash.update(b"active allied flares\0");
        let active = || {
            self.by_sender
                .iter()
                .filter(|(_, flare)| flare.expires_at > now)
        };
        hash.update(&(active().count() as u64).to_le_bytes());
        for (sender, flare) in active() {
            hash.update(&sender.0.to_le_bytes());
            hash.update(&flare.tile.x.to_le_bytes());
            hash.update(&flare.tile.y.to_le_bytes());
            hash.update(&flare.expires_at.to_le_bytes());
            hash.update(&(flare.allies.len() as u64).to_le_bytes());
            for ally in &flare.allies {
                hash.update(&ally.0.to_le_bytes());
            }
        }
    }
}

impl GameWorld {
    pub fn signal_allies(&mut self, player: PlayerId, tile: TileCoord) -> Result<(), EconomyError> {
        if self.surrendered_to(player).is_some() || !self.economy.players.contains_key(&player) {
            return Err(EconomyError::InvalidDiplomaticSeat);
        }
        if !(0..self.config.width_tiles).contains(&tile.x)
            || !(0..self.config.height_tiles).contains(&tile.y)
        {
            return Err(GameWorldError::InvalidPosition.into());
        }
        let allies = self
            .diplomatic_overrides(player)
            .filter(|&(_, stance)| stance == DiplomaticStance::Ally)
            .map(|(ally, _)| ally)
            .collect();
        let expires_at = self
            .tick
            .0
            .saturating_add(FLARE_SECONDS * u64::from(self.config.tick_hz));
        let flares = &mut self.diplomacy.flares;
        if flares.latest_expiry <= self.tick.0 {
            flares.by_sender.clear();
        }
        flares.latest_expiry = expires_at;
        flares.by_sender.insert(
            player,
            Flare {
                tile,
                expires_at,
                allies,
            },
        );
        flares.sent += 1;
        Ok(())
    }

    pub fn allied_flares(
        &self,
        viewer: PlayerId,
    ) -> impl Iterator<Item = (PlayerId, TileCoord, u64)> + '_ {
        let flares = &self.diplomacy.flares;
        (self.tick.0 < flares.latest_expiry)
            .then(|| {
                std::iter::once(viewer).chain(
                    self.diplomatic_overrides(viewer)
                        .filter(|&(_, stance)| stance == DiplomaticStance::Ally)
                        .map(|(sender, _)| sender),
                )
            })
            .into_iter()
            .flatten()
            .filter_map(move |sender| {
                let flare = flares.by_sender.get(&sender)?;
                (self.tick.0 < flare.expires_at
                    && (sender == viewer || flare.allies.contains(&viewer)))
                .then_some((sender, flare.tile, flare.expires_at))
            })
    }

    pub fn diplomacy_flares_sent(&self) -> u64 {
        self.diplomacy.flares.sent
    }
}
