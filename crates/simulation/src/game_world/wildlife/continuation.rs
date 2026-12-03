//! Same-profession food replacement through the existing wildlife cell index.
use super::{AnimalKind, GameAnimal, cell_of, distance, radius};
use crate::{GameWorld, TileVisibility, VILLAGE_RULES};
use aoe_core::{EntityId, PlayerId, TileCoord, WorldPosition};

#[derive(Clone, Copy, Debug)]
pub(super) struct PreyPatch {
    pub(super) herd: Option<EntityId>,
    pub(super) kind: AnimalKind,
    pub(super) tile: TileCoord,
}

impl GameWorld {
    pub(super) fn prey_patch(&self, id: EntityId) -> Option<PreyPatch> {
        self.wildlife.carcass_patches.get(&id).copied().or_else(|| {
            let a = self.animal(id)?;
            Some(PreyPatch {
                herd: self.wildlife.recovery.membership.get(&id).copied(),
                kind: a.kind,
                tile: a.position.tile_floor(),
            })
        })
    }

    /// At most sixteen eight-tile cells for the shared ten-tile replacement
    /// radius. Work depends on nearby animals, never on distant seats or map
    /// area. Equal distances choose the smaller identity on every replay.
    pub(crate) fn next_food_animal(
        &mut self,
        player: PlayerId,
        from: TileCoord,
        kind: AnimalKind,
        exclude: EntityId,
        worker: EntityId,
    ) -> Option<GameAnimal> {
        let herd = self.prey_patch(exclude).and_then(|patch| patch.herd);
        let reach = VILLAGE_RULES.replacement_radius_tiles;
        let min = cell_of(TileCoord::new(from.x - reach, from.y - reach));
        let max = cell_of(TileCoord::new(from.x + reach, from.y + reach));
        let origin = WorldPosition::from_tile_center(from).ok()?;
        let squared = radius(i64::from(reach));
        let mut nearest: Option<(i64, EntityId, GameAnimal)> = None;
        for y in min.1..=max.1 {
            for x in min.0..=max.0 {
                self.wildlife.stats.food_search_cells =
                    self.wildlife.stats.food_search_cells.saturating_add(1);
                let Some(ids) = self.wildlife.cells.get(&(x, y)) else {
                    continue;
                };
                for id in ids {
                    self.wildlife.stats.food_search_candidates =
                        self.wildlife.stats.food_search_candidates.saturating_add(1);
                    let Some(a) = self.wildlife.animals.get(id).map(|a| a.state) else {
                        continue;
                    };
                    let same_patch = a.kind == kind
                        && kind != AnimalKind::Wolf
                        && (kind != AnimalKind::Sheep || a.owner == Some(player))
                        && herd.is_none_or(|herd| {
                            self.prey_patch(a.id)
                                .is_some_and(|patch| patch.herd == Some(herd))
                        });
                    let gap = distance(origin, a.position);
                    // The work-spot search is by far the dearest test, so it
                    // runs last and only for an animal that would be chosen.
                    if *id == exclude
                        || a.food_remaining == 0
                        || !same_patch
                        || gap > squared
                        || nearest
                            .as_ref()
                            .is_some_and(|(d, id, _)| (gap, a.id) >= (*d, *id))
                        || (a.owner != Some(player)
                            && self.visibility(player, a.position.tile_floor())
                                != TileVisibility::Visible)
                        || !self.animal_has_work_slot(a.id, a.kind, worker)
                        || !self.walking_resource_reachable(worker, a.position.tile_floor())
                        || !self.resource_has_work_spot(worker, a.position.tile_floor())
                    {
                        continue;
                    }
                    nearest = Some((gap, a.id, a));
                }
            }
        }
        nearest.map(|(_, _, animal)| animal)
    }
}
