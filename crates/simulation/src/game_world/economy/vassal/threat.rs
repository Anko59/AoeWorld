//! Attacks by structures and by units just outside the territory still raise
//! an alert. Read only recent hit sources on the protected units and plan sites.
use super::super::garrison::office::Seat;
use super::*;
use crate::GameUnit;
impl GameWorld {
    /// Only read the domains of players due for a safety check. Within
    /// each player the seats come in holder order, even before a first walk.
    pub(in super::super) fn vassal_seats(
        &self,
        due: impl Fn(PlayerId) -> bool,
    ) -> impl Iterator<Item = Seat> {
        self.economy
            .walking
            .vassals
            .players()
            .filter(move |&player| due(player))
            .flat_map(move |player| self.vassals_of(player))
            .map(|(_, d)| Seat {
                player: d.player,
                at: d.center,
                shelter: d.castle,
            })
    }

    pub(super) fn vassal_recent_attacker(
        &self,
        id: EntityId,
        units: &[GameUnit],
    ) -> Option<(EntityId, WorldPosition)> {
        let d = &self.economy.vassals.domains[&id];
        // The cached plan: re-planning here would scan the whole domain.
        let structures = std::iter::once(d.castle)
            .chain(d.plan.iter().filter_map(|site| self.building_at(site.tile)));
        let hits = units
            .iter()
            .filter(|u| u.player == d.player)
            .filter_map(|u| u.last_hit)
            .chain(structures.filter_map(|id| {
                self.economy
                    .buildings
                    .get(&id)
                    .filter(|b| b.player == d.player)
                    .and_then(|b| b.last_hit)
            }));
        hits.filter(|hit| {
            self.tick.0.saturating_sub(hit.tick.0) <= u64::from(self.config.tick_hz) * 10 + 20
        })
        .filter_map(|hit| {
            if let Some(u) = self.unit(hit.attacker).filter(|u| {
                self.is_enemy(d.player, u.player)
                    && u.hp > 0
                    && self.unit_visible_to(d.player, u.id)
                    && !self.spy_hidden(u.id)
            }) {
                return Some((u.id, u.position));
            }
            let b = self.building(hit.attacker).filter(|b| {
                self.is_enemy(d.player, b.player)
                    && b.hp > 0
                    && self.building_visible_to(d.player, b.footprint)
            })?;
            // An ordinary march needs a walkable destination, not the
            // blocked centre of the attacking building.
            let tile = super::super::placement::perimeter(b.footprint)
                .into_iter()
                .filter(|tile| self.tile_passable(*tile))
                .min_by_key(|tile| {
                    (
                        super::super::placement::distance_squared(*tile, d.center),
                        tile.y,
                        tile.x,
                    )
                })?;
            Some((b.id, WorldPosition::from_tile_center(tile).ok()?))
        })
        .min_by_key(|(attacker, _)| *attacker)
    }
}
