//! Compact native actor tags shared by scene selection and all renderers.
use super::SceneUnitKind;
#[path = "scene_types/actor_map.rs"]
mod mapping;
const IMPORTED: u16 = 1 << 15;
const CORPSE: u16 = 1 << 14;
const BUILDING: u16 = 1 << 13;
const INDEX: u16 = BUILDING - 1;
// Named actor tags are compact. The remaining wildlife slots carry their
// native index and two bits for ground ordering and the unowned marker.
const WILDLIFE: u16 = 1 << 12;
const WILD_FLAGS: &[(bool, bool)] = aoe_core::unit_roster!(animal_flags);
const _: () = assert!(mapping::ACTORS.len() + WILD_FLAGS.len() <= WILDLIFE as usize);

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
        let slot = usize::from(index);
        if let Some(&named) = mapping::ACTORS.get(slot) {
            return named;
        }
        let Some(&(unowned, corpse)) = WILD_FLAGS.get(slot - mapping::ACTORS.len()) else {
            return Self::Scout;
        };
        Self(WILDLIFE | index | (u16::from(unowned) * BUILDING) | (u16::from(corpse) * CORPSE))
    }
    pub(in crate::game_renderer) fn wildlife_corpse(self) -> bool {
        !self.is_imported() && self.0 & (WILDLIFE | CORPSE) == (WILDLIFE | CORPSE)
    }
    pub(in crate::game_renderer) fn unowned_wildlife(self) -> bool {
        !self.is_imported() && self.0 & (WILDLIFE | BUILDING) == (WILDLIFE | BUILDING)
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
        if self.0 & WILDLIFE != 0 {
            return Some(usize::from(self.0 & (WILDLIFE - 1)));
        }
        usize::from(self.0)
            .checked_sub(mapping::BASE)
            .and_then(|i| mapping::SLOTS.get(i).copied())
    }
}
