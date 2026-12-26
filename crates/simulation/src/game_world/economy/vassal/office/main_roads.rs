//! What the Vassals of a player say about the roads between his towns.
use super::super::super::main_roads::RoadWorks;
use super::super::super::placement::distance_squared;
use super::*;

impl GameWorld {
    /// Who lays a main road at `at`, or `None` where the Vassals' settings
    /// want no roads: the nearest Vassal at work who lays roads. A player
    /// without one, or whose Vassals rest, leaves it to a Steward, who keeps
    /// back what a Vassal keeps by default.
    pub(in super::super::super) fn road_works(
        &self,
        player: PlayerId,
        at: TileCoord,
    ) -> Option<RoadWorks> {
        let mut seated = false;
        let mut wanted = false;
        let mut nearest: Option<((u64, EntityId), VassalSettings)> = None;
        for (id, d) in self.vassals_of(player) {
            seated = true;
            let settings = d.status.settings;
            if settings.roads == 0 {
                continue;
            }
            wanted = true;
            let place = (distance_squared(d.center, at), id);
            if settings.speed > 0 && nearest.is_none_or(|(known, _)| place < known) {
                nearest = Some((place, settings));
            }
        }
        if seated && !wanted {
            return None;
        }
        let holder = nearest.map(|((_, id), _)| id);
        let settings = nearest.map_or_else(VassalSettings::default, |(_, settings)| settings);
        let income = holder.map_or([0; 4], |id| self.works_income(id, settings));
        // The Vassal's own land keeps the other half of his foundations.
        let share = if holder.is_some() { 2 } else { 1 };
        Some(RoadWorks {
            holder,
            reserve: settings.reserve(income),
            limit: settings.foundation_limit().div_ceil(share),
        })
    }

    /// Whether one working Vassal holds this town and another, and still
    /// has roads to survey or lay. Inspect his plan once for all such pairs.
    pub(in super::super::super) fn vassal_paves(
        &self,
        player: PlayerId,
        a: TileCoord,
        others: &[TileRect],
    ) -> bool {
        self.vassals_of(player).any(|(_, d)| {
            let settings = d.status.settings;
            let province = self.economy.provinces.at(d.center);
            let holds = |tile: TileCoord| {
                tile.x.abs_diff(d.center.x) <= VASSAL_RADIUS.unsigned_abs()
                    && tile.y.abs_diff(d.center.y) <= VASSAL_RADIUS.unsigned_abs()
                    && self.economy.provinces.contains(province, tile)
            };
            settings.roads > 0
                && settings.speed > 0
                && holds(a)
                && others.iter().any(|b| holds(b.min))
                && (d.pending.is_some()
                    || d.plan.iter().any(|site| {
                        site.kind == BuildingKind::Road
                            && !d.refused.contains_key(&site.tile)
                            && self.building_at_for(player, site.tile).is_none()
                    }))
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/economy/main_roads/holders.rs"]
mod tests;
