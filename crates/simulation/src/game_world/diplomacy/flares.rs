use super::*;
use crate::GameWorldError;

const FLARE_SECONDS: u64 = 3;

#[derive(Debug, Default)]
pub(super) struct Flares {
    latest_expiry: u64,
    by_sender: BTreeMap<PlayerId, Flare>,
    sent: u64,
}

#[derive(Debug)]
struct Flare {
    tile: TileCoord,
    expires_at: u64,
    allies: BTreeSet<PlayerId>,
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
