//! The DAT recipes of trees, plants, rocks and cliffs, found by unit id.

/// Recipes in load order, with one slot per unit id up to the largest held:
/// a look-up reads one recipe however many there are. Unit ids are the small
/// non-negative numbers of the DAT file.
pub struct ByUnitId<T> {
    recipes: Vec<T>,
    /// By unit id: one plus the place of its recipe, zero when there is none.
    slots: Vec<u32>,
}

impl<T> Default for ByUnitId<T> {
    fn default() -> Self {
        Self {
            recipes: Vec::new(),
            slots: Vec::new(),
        }
    }
}

impl<T> ByUnitId<T> {
    /// Adds the recipe of `unit_id`. A repeated id keeps the first one.
    pub(crate) fn insert(&mut self, unit_id: i32, recipe: T) {
        self.recipes.push(recipe);
        let Ok(id) = usize::try_from(unit_id) else {
            return;
        };
        if self.slots.len() <= id {
            self.slots.resize(id + 1, 0);
        }
        if self.slots[id] == 0 {
            self.slots[id] = self.recipes.len() as u32;
        }
    }

    /// The recipe of `unit_id`, if the pack has one.
    pub fn get(&self, unit_id: i32) -> Option<&T> {
        let slot = *self.slots.get(usize::try_from(unit_id).ok()?)?;
        let recipe = self.recipes.get((slot as usize).checked_sub(1)?)?;
        #[cfg(any(feature = "frame-bench", test))]
        crate::frame_cost::add(crate::frame_cost::Counter::NatureArtEntries, 1);
        Some(recipe)
    }

    /// Every recipe, in load order.
    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.recipes.iter()
    }
}

#[cfg(target_arch = "wasm32")]
impl ByUnitId<crate::BuildingArt> {
    pub fn push(&mut self, recipe: crate::BuildingArt) {
        self.insert(recipe.unit_id, recipe);
    }
}

#[path = "nature_art/tests.rs"]
#[cfg(test)]
mod tests;
