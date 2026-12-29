//! One bit per entity id: a dense, constant-time "might this id be here?"
//! in front of ordered sets that a hot caller mostly misses.
//!
//! Every unit step wakes its unit in the acquisition rest (`Quiet`) and the
//! healing rest (`Rest`). Almost every stepping unit is neither asleep nor
//! parked there, yet each wake walked three or four ordered maps to find
//! that out: about 800 instructions a step, 10M a tick on the tick thread
//! at 185k units (asia-10, #978). A set bit means the id may be resting;
//! a clear bit means it certainly is not, so the wake returns at once.
use aoe_core::EntityId;

#[derive(Debug, Default)]
pub(crate) struct Marks {
    words: Vec<u64>,
}

impl Marks {
    pub(crate) fn storage_bytes(&self) -> usize {
        crate::game_world::changes::memory::vector(&self.words)
    }

    #[inline]
    pub(super) fn word(&self, first: usize) -> u64 {
        self.words.get(first / 64).copied().unwrap_or(0)
    }

    #[inline]
    fn address(id: EntityId) -> (usize, u64) {
        let index = id.0 as usize;
        (index / 64, 1_u64 << (index % 64))
    }

    #[inline]
    pub(crate) fn contains(&self, id: EntityId) -> bool {
        let (word, bit) = Self::address(id);
        self.words.get(word).is_some_and(|w| w & bit != 0)
    }

    pub(crate) fn insert(&mut self, id: EntityId) {
        let (word, bit) = Self::address(id);
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        self.words[word] |= bit;
    }

    #[inline]
    pub(crate) fn remove(&mut self, id: EntityId) {
        let (word, bit) = Self::address(id);
        if let Some(w) = self.words.get_mut(word) {
            *w &= !bit;
        }
    }

    pub(crate) fn clear(&mut self) {
        self.words.clear();
    }
}
