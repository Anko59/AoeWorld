//! The enemy buildings a decision knows, read from the view once.
use super::Context;
use crate::view::Building;

impl Context<'_> {
    /// Every enemy building the seat knows. The view does not change during
    /// a decision, so the list is copied out of it once.
    pub fn enemy_buildings(&self) -> &[Building] {
        self.enemy_buildings
            .get_or_init(|| self.world.known_enemy_buildings())
    }
}
