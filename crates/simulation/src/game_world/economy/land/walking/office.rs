//! Retain the current exact input for an office. A gate toggle or a new wall
//! is repaired from it in place (`Field::repaired`), so no second copy of the
//! terrain and cost grids is kept to switch back to.
use super::{Claim, Field, GameWorld, PatchBlocks, PlayerId, TileRect, field::TerrainKey};
use std::sync::Arc;

#[derive(Debug)]
pub(super) struct OfficeField {
    revision: u64,
    /// The owner's newest exploration inside the field's box.
    explored: u64,
    pub(super) active: Variant,
}

#[derive(Debug, Clone)]
pub(super) struct Variant {
    pub(super) field: Arc<Field>,
    pub(super) claims: Arc<[Claim]>,
    patch_revision: u64,
}

/// The walking ground of an office, before the patches it can claim: only
/// reads the world, so every office's is computed side by side.
pub(super) struct Reach {
    revision: u64,
    explored: u64,
    field: Arc<Field>,
    /// Of the same ground and the same patches as before.
    claims: Option<Arc<[Claim]>>,
}

impl Reach {
    pub(super) fn claimed(&self) -> bool {
        self.claims.is_some()
    }

    pub(super) fn claim(
        self,
        blocks: &mut Option<PatchBlocks<'_>>,
        patch_revision: u64,
    ) -> OfficeField {
        let field = self.field;
        let claims = self.claims.unwrap_or_else(|| {
            blocks
                .as_mut()
                .map_or_else(Arc::default, |store| store.claims(&field))
        });
        OfficeField {
            revision: self.revision,
            explored: self.explored,
            active: Variant {
                field,
                claims,
                patch_revision,
            },
        }
    }
}

impl OfficeField {
    pub(super) fn refresh(
        world: &GameWorld,
        player: PlayerId,
        origin: TileRect,
        previous: Option<&Self>,
    ) -> Option<Reach> {
        let cache = &world.economy.walking;
        let bounds = Field::bounds(world, origin);
        let revision = cache.latest(bounds);
        // An AI realm's domain does not follow explored ground: its villagers walk where the old
        // AI sent them, and a Steward claims what its villagers can reach (`realm_knows_map`).
        let knows_map = world.realm_knows_map(player);
        let explored = if knows_map {
            0
        } else {
            world.explored_revision(player, bounds)
        };
        let mut reused = previous
            .filter(|old| {
                old.revision == revision
                    && old.explored == explored
                    && old.active.field.terrain.origin == origin
            })
            .map(|old| &old.active);
        let field = if let Some(reused) = reused {
            reused.field.clone()
        } else {
            let terrain = TerrainKey::new(world, player, origin, bounds);
            let terrain = if knows_map {
                terrain
            } else {
                terrain.within_explored(world, player)
            };
            reused = previous
                .map(|old| &old.active)
                .filter(|v| v.field.terrain == terrain);
            if let Some(reused) = reused {
                reused.field.clone()
            } else if let Some(old) = previous {
                Arc::new(Field::repaired(world, terrain, &old.active.field)?)
            } else {
                Arc::new(Field::new(world, terrain)?)
            }
        };
        let claims = reused
            .filter(|v| v.patch_revision == cache.patch_revision)
            .map(|v| v.claims.clone());
        Some(Reach {
            revision,
            explored,
            field,
            claims,
        })
    }

    pub(super) fn current(&self, world: &GameWorld, player: PlayerId) -> bool {
        let bounds = self.active.field.terrain.bounds;
        self.revision == world.economy.walking.latest(bounds)
            && self.explored
                == if world.realm_knows_map(player) {
                    0
                } else {
                    world.explored_revision(player, bounds)
                }
    }
}
