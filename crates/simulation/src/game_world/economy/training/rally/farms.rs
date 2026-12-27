//! The farm for a villager whose own choice is another one's already.
use crate::game_world::economy::gathering::WorkTarget;
use crate::{BuildingKind, GameWorld, VILLAGE_RULES};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect, ring_distance};
use std::collections::BTreeSet;

fn middle(field: TileRect) -> TileCoord {
    TileCoord::new(
        field.min.x + field.width() / 2,
        field.min.y + field.height() / 2,
    )
}

impl GameWorld {
    /// A farm takes one villager. The next one trained for it takes the
    /// nearest farm of their owner that nobody works or comes back to. A
    /// Steward gives its own villagers their work.
    pub(super) fn farm_at_rally(&mut self, id: EntityId, player: PlayerId, farm: EntityId) -> bool {
        if !self.sheltered_farms(player).contains(&farm) && self.farm_is_free(player, farm, id) {
            return self.issue_farm(player, id, farm).is_ok();
        }
        self.farm_beside_taken(id, player, farm)
    }

    /// Sends `id` to the nearest free farm around `taken`, unless a Steward
    /// employs them.
    pub(in crate::game_world::economy) fn farm_beside_taken(
        &mut self,
        id: EntityId,
        player: PlayerId,
        taken: EntityId,
    ) -> bool {
        let Some(field) = self.economy.buildings.get(&taken).map(|b| b.footprint) else {
            return false;
        };
        if self.steward_employs(player, id) {
            return false;
        }
        let sheltered = self.sheltered_farms(player);
        let from = middle(field);
        let radius = VILLAGE_RULES.replacement_radius_tiles;
        // Only the ground around is read, however many farms the realm has.
        let around = (-radius - 1..=radius + 1)
            .flat_map(|y| (-radius - 1..=radius + 1).map(move |x| (x, y)))
            .filter_map(|(x, y)| self.building_at_tile(TileCoord::new(from.x + x, from.y + y)))
            .collect::<BTreeSet<_>>();
        let mut free = around
            .into_iter()
            .filter_map(|farm| {
                let b = self.economy.buildings.get(&farm)?;
                let away = ring_distance(b.footprint, from);
                (b.kind == BuildingKind::Farm
                    && b.player == player
                    && b.is_complete()
                    && b.food_remaining.is_some_and(|food| food > 0)
                    && away <= u64::from(radius.unsigned_abs()).pow(2)
                    && !sheltered.contains(&farm)
                    && self.farm_is_free(player, farm, id)
                    && self.walking_resource_in_place_of(id, from, middle(b.footprint)))
                .then_some((away, farm))
            })
            .collect::<Vec<_>>();
        free.sort_unstable();
        free.into_iter()
            .any(|(_, farm)| self.issue_farm(player, id, farm).is_ok())
    }

    /// Nobody but `except` works this farm, builds on it or will come back to it.
    fn farm_is_free(&self, player: PlayerId, farm: EntityId, except: EntityId) -> bool {
        let target = WorkTarget::Farm(farm);
        self.economy.gatherers.occupied(target, except) == 0
            && self.economy.builders.assigned_count(farm) == 0
            && !self.farm_kept(farm, except)
            && !self
                .economy
                .dispatch
                .lent
                .values()
                .any(|job| job.1 == target)
            && !self.steward_holds_job_at(player, target)
    }
}
