//! Living animals and the numbers of the land, for recreation from an
//! immutable map package.
use super::{HERD_RECRUIT_ID_START, Range, RangeId};
use crate::GameWorld;
use crate::game_world::snapshot::AnimalRecord;
use aoe_map::ResourceOverlayError;
use serde::{Deserialize, Serialize};

/// A complete replacement for the starting wildlife. An empty snapshot
/// records extinction.
#[derive(Debug, Deserialize, Serialize)]
pub struct MapHerdSnapshot {
    animals: Vec<AnimalRecord>,
    ranges: Vec<(RangeId, Range)>,
    next_recruit: u32,
}

impl GameWorld {
    pub fn wildlife_revision(&self) -> u64 {
        self.wildlife.revision
    }

    pub fn map_herd_snapshot(&self) -> MapHerdSnapshot {
        let mut ranges = self.range_records();
        // The restored game starts its clock again.
        for (_, range) in &mut ranges {
            range.seen = 0;
        }
        MapHerdSnapshot {
            animals: self.animal_records(),
            ranges,
            next_recruit: self.wildlife.next_herd_recruit,
        }
    }

    /// Replaces freshly seeded animals. The resource overlay and village ground
    /// have already been restored, so survivors can be placed on current terrain.
    pub fn restore_map_herds(
        &mut self,
        checkpoint: MapHerdSnapshot,
    ) -> Result<(), ResourceOverlayError> {
        let invalid = ResourceOverlayError::InvalidSnapshot;
        let end = HERD_RECRUIT_ID_START
            .checked_add(checkpoint.next_recruit)
            .ok_or(invalid)?;
        if self.tick.0 != 0
            || checkpoint
                .animals
                .windows(2)
                .any(|pair| pair[0].id >= pair[1].id)
            || checkpoint.animals.iter().any(|animal| {
                animal.id.0 >= end
                    || !(1..=animal.kind.rules().hp).contains(&animal.hp)
                    || animal.hp_quarters >= 4
                    || animal.food_remaining > animal.kind.rules().food
            })
        {
            return Err(invalid);
        }

        self.remove_animals_matching(|_| true);
        for record in &checkpoint.animals {
            self.restore_map_animal(record).ok_or(invalid)?;
        }
        self.wildlife.next_herd_recruit = checkpoint.next_recruit;
        self.restore_ranges(&checkpoint.ranges);
        self.wildlife.revision = 1;
        Ok(())
    }
}
