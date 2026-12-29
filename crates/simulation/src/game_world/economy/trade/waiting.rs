//! Tells the owner of a trader that waits because no partner is in reach.
use super::TradeRun;
use crate::{GameUnit, GameWorld, UnitKind};
use aoe_core::{AlertKind, EntityId};

impl GameWorld {
    /// Told once, not for every trader: the others wait for the same reason.
    pub(super) fn tell_trader_waits(&mut self, id: EntityId, unit: &GameUnit, run: &mut TradeRun) {
        let home = self.economy.buildings.get(&run.from);
        // At a friend's Market it waits for one of its owner's instead.
        if run.told || home.is_none_or(|b| b.player != unit.player) {
            return;
        }
        run.told = true;
        let owner = |id| self.unit(id).map(|u| (u.player, u.kind));
        let known = self
            .economy
            .trade
            .iter()
            .any(|(&other, run)| run.told && owner(other) == Some((unit.player, unit.kind)));
        if known {
            return;
        }
        let (trader, site) = match unit.kind {
            UnitKind::TradeCog => ("Trade Cog", "Dock"),
            _ => ("Trade Cart", "Market"),
        };
        let at = unit.position.tile_floor();
        let province = self.economy.provinces.at(at);
        self.raise_alert(
            unit.player,
            AlertKind::TraderWaits,
            Some(id),
            None,
            (at, province),
            format!(
                "Your {trader} waits: it needs a friend's {site} it can reach, more than 12 tiles away."
            ),
        );
    }
}
