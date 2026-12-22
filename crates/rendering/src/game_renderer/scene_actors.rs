//! Compact native actor tags shared by scene selection and all renderers.
use super::SceneUnitKind;
#[path = "scene_types/actor_map.rs"]
mod mapping;
const IMPORTED: u16 = 1 << 15;
const CORPSE: u16 = 1 << 14;
const BUILDING: u16 = 1 << 13;
const INDEX: u16 = BUILDING - 1;

impl SceneUnitKind {
    pub fn imported_actor(slot: u16, corpse: bool, building: bool) -> Option<Self> {
        (slot <= INDEX).then_some(Self(
            IMPORTED | (u16::from(corpse) * CORPSE) | (u16::from(building) * BUILDING) | slot,
        ))
    }

    pub(in crate::game_renderer) fn is_imported(self) -> bool {
        self.0 & IMPORTED != 0
    }

    pub(in crate::game_renderer) fn imported_building(self) -> bool {
        self.is_imported() && self.0 & BUILDING != 0
    }

    pub(in crate::game_renderer) fn imported_corpse(self) -> bool {
        self.is_imported() && self.0 & CORPSE != 0
    }

    pub fn actor(index: u16) -> Self {
        mapping::ACTORS
            .get(usize::from(index))
            .copied()
            .unwrap_or(Self::Scout)
    }
    pub(in crate::game_renderer) fn native_directions(self) -> bool {
        self.is_imported()
            || self
                .actor_slot()
                .is_some_and(|slot| !matches!(slot, 72 | 73 | 120 | 223))
    }
    /// Which immutable animation row this pose uses, including native art.
    pub fn actor_slot(self) -> Option<usize> {
        if self.is_imported() {
            return Some(usize::from(self.0 & INDEX));
        }
        usize::from(self.0)
            .checked_sub(mapping::BASE)
            .and_then(|i| mapping::SLOTS.get(i).copied())
    }
}
