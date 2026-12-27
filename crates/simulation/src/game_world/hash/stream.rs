//! Batch the small little-endian writes of a replay. Flushing does not end
//! a digest or start a new one. Section and block boundaries stay unchanged.
use super::super::{HitRecord, combat};

const BATCH: usize = 16 * 1024;

pub(in crate::game_world) struct Stream<'a> {
    digest: &'a mut blake3::Hasher,
    bytes: Vec<u8>,
    #[cfg(test)]
    pub(super) batches: usize,
}

impl<'a> Stream<'a> {
    pub(in crate::game_world) fn new(digest: &'a mut blake3::Hasher) -> Self {
        Self {
            digest,
            bytes: Vec::with_capacity(BATCH),
            #[cfg(test)]
            batches: 0,
        }
    }

    #[inline]
    pub(in crate::game_world) fn update(&mut self, data: &[u8]) -> &mut Self {
        let tail = if data.len() > BATCH - self.bytes.len() {
            let (blocks, tail) = data.as_chunks::<BATCH>();
            let digest = self.flush();
            if !blocks.is_empty() {
                digest.update(blocks.as_flattened());
            }
            tail
        } else {
            data
        };
        self.bytes.extend_from_slice(tail);
        self
    }

    // Most units and buildings have no last hit. Keep that single tag
    // in the batch and leave the variable record to the combat encoder.
    pub(in crate::game_world) fn hit(&mut self, hit: Option<HitRecord>) {
        if hit.is_some() {
            combat::hash_hit(self.flush(), hit);
        } else {
            self.update(&[0]);
        }
    }

    /// Hand off to an external encoder, or read a diagnostic checkpoint.
    pub(super) fn flush(&mut self) -> &mut blake3::Hasher {
        if !self.bytes.is_empty() {
            self.digest.update(&self.bytes);
            self.bytes.clear();
            #[cfg(test)]
            {
                self.batches += 1;
            }
        }
        self.digest
    }
}

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        self.flush();
    }
}
