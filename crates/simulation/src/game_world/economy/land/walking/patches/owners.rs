//! An 8×8 patch block usually belongs to one office. Keep a bit for each
//! claimed tile. Only blocks shared by offices need individual IDs.
use super::{CELLS, EntityId};

const _: () = assert!(CELLS == u64::BITS as usize);

#[derive(Clone, Debug)]
pub(in super::super) enum Owners {
    One { owner: EntityId, claimed: u64 },
    Mixed(Box<[Option<EntityId>; CELLS]>),
}

impl Owners {
    pub(super) fn empty(owner: EntityId) -> Self {
        Self::One { owner, claimed: 0 }
    }

    #[inline]
    pub(in super::super) fn get(&self, slot: usize) -> Option<EntityId> {
        match self {
            Self::One { owner, claimed } => (claimed & (1 << slot) != 0).then_some(*owner),
            Self::Mixed(ids) => ids[slot],
        }
    }

    pub(super) fn put(&mut self, slot: usize, id: EntityId) {
        match self {
            Self::One { owner, claimed } if *owner == id => *claimed |= 1 << slot,
            Self::One { .. } => {
                let mut ids = Box::new(std::array::from_fn(|i| self.get(i)));
                ids[slot] = Some(id);
                *self = Self::Mixed(ids);
            }
            Self::Mixed(ids) => ids[slot] = Some(id),
        }
    }

    /// Whether this was the last tile of the block.
    pub(super) fn remove(&mut self, slot: usize) -> bool {
        match self {
            Self::One { claimed, .. } => {
                *claimed &= !(1 << slot);
                *claimed == 0
            }
            Self::Mixed(ids) => {
                ids[slot] = None;
                ids.iter().all(Option::is_none)
            }
        }
    }
}

#[cfg(test)]
mod tests;
