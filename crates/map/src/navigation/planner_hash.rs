use super::{ReconstructionPhase, ReconstructionState, RoutePlanner, SearchState, Terminal};
use crate::{EnvironmentPageError, RegionReachability};
use aoe_core::TileCoord;

/// A digest of a set that does not depend on the order it is read in, so a
/// hash table or a heap is hashed as it lies, without sorting it (#1286).
/// Every entry is scrambled into 128 bits and the results are added up. The
/// caller hashes the number of entries too. Blake3 still hashes the sum, so a
/// divergence goes unseen only if two sums of 128 bits happen to be equal.
#[derive(Default)]
pub(super) struct SetDigest(u128);

impl SetDigest {
    /// Adds an entry of 192 bits: two that differ in `last` only, or only
    /// before it, are never scrambled alike.
    pub(super) fn add(&mut self, tile: TileCoord, value: u64, last: u64) {
        let first = scramble(u128::from(packed(tile)) | (u128::from(value) << 64));
        self.0 = self.0.wrapping_add(scramble(first ^ u128::from(last)));
    }

    /// Adds an entry of 128 bits: no two are scrambled alike.
    pub(super) fn add_pair(&mut self, tile: TileCoord, value: u64) {
        self.0 = self.0.wrapping_add(scramble(
            u128::from(packed(tile)) | (u128::from(value) << 64),
        ));
    }

    pub(super) fn update_hash(&self, hash: &mut blake3::Hasher) {
        hash.update(&self.0.to_le_bytes());
    }
}

fn packed(tile: TileCoord) -> u64 {
    u64::from(tile.x as u32) | (u64::from(tile.y as u32) << 32)
}

/// Adding a constant, multiplying by an odd number and folding the high half
/// onto the low one can each be undone, so this is a bijection.
fn scramble(entry: u128) -> u128 {
    const START: u128 = 0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c835;
    const ODD: u128 = 0x2360_ed05_1fc6_5da4_4385_df64_9fcc_f645;
    let mut mixed = entry.wrapping_add(START);
    for _ in 0..3 {
        mixed = mixed.wrapping_mul(ODD);
        mixed ^= mixed >> 64;
    }
    mixed
}

fn environment_error_tag(error: EnvironmentPageError) -> u8 {
    match error {
        EnvironmentPageError::Missing => 0,
        EnvironmentPageError::Corrupt => 1,
        EnvironmentPageError::Unavailable => 2,
        EnvironmentPageError::Cancelled => 3,
        EnvironmentPageError::Invalid => 4,
    }
}

impl RoutePlanner {
    /// State of a retained search for diagnosis. Canonical encoding is separate.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn replay_progress(&self) -> String {
        use std::fmt::Write as _;

        let Self {
            origin,
            destination,
            resolved_destination,
            leg_origin,
            work,
            leg_work,
            expansions,
            validation_step,
            pocket_checked,
            guidance_checked,
            route_cursor,
            ..
        } = self;
        let mut detail = format!(
            "({},{}) -> ({},{}), leg ({},{}), work {work}/{leg_work}, expansions {expansions}, validation {validation_step}, pocket checked {pocket_checked}, guidance checked {guidance_checked}, cursor {route_cursor}",
            origin.x, origin.y, destination.x, destination.y, leg_origin.x, leg_origin.y
        );
        if let Some(target) = resolved_destination {
            let _ = write!(detail, ", resolved ({},{})", target.x, target.y);
        }
        if let Some(proof) = &self.region_proof {
            let _ = write!(detail, ", region {:?}", proof.reachable);
        }
        if let Some(search) = &self.hierarchy {
            let (phase, credit, cost, pops, pending, chunks) = search.replay_progress();
            let _ = write!(
                detail,
                ", portal phase {phase} credit {credit}/{cost} pops {pops} preparing {pending:?} chunks {chunks}"
            );
        }
        if let Some(search) = &self.resolution {
            let (phase, credit, cost, spent, chunks) = search.replay_progress();
            let _ = write!(
                detail,
                ", component phase {phase} credit {credit}/{cost} work {spent} chunks {chunks}"
            );
        }
        if let Some(pocket) = &self.pocket {
            let _ = write!(detail, ", pocket entries {}", pocket.retained_entries());
        }
        if let Some(search) = &self.search {
            let _ = write!(
                detail,
                ", local open {} records {} active {:?}",
                search.open.len(),
                search.records.len(),
                search.active
            );
        }
        if let Some(state) = &self.reconstruction {
            let _ = write!(
                detail,
                ", reconstruct at ({},{})",
                state.current.x, state.current.y
            );
        }
        detail
    }

    pub fn update_hash(&self, hash: &mut blake3::Hasher) {
        hash.update(&self.origin.x.to_le_bytes());
        hash.update(&self.origin.y.to_le_bytes());
        hash.update(&self.destination.x.to_le_bytes());
        hash.update(&self.destination.y.to_le_bytes());
        hash.update(&[u8::from(self.resolved_destination.is_some())]);
        if let Some(target) = self.resolved_destination {
            hash.update(&target.x.to_le_bytes());
            hash.update(&target.y.to_le_bytes());
        }
        if let Some((from, stamp)) = self.resolved_disconnection.as_deref() {
            hash.update(b"resolved-disconnection");
            hash.update(&from.x.to_le_bytes());
            hash.update(&from.y.to_le_bytes());
            hash.update(stamp);
        }
        hash.update(&self.max_work.to_le_bytes());
        hash.update(&self.work.to_le_bytes());
        hash.update(&self.expansions.to_le_bytes());
        hash.update(&self.leg_origin.x.to_le_bytes());
        hash.update(&self.leg_origin.y.to_le_bytes());
        hash.update(&self.leg_work.to_le_bytes());
        match self.leg_best {
            None => hash.update(&[0]),
            Some((tile, remaining)) => {
                hash.update(&[1]);
                hash.update(&tile.x.to_le_bytes());
                hash.update(&tile.y.to_le_bytes());
                hash.update(&remaining.to_le_bytes())
            }
        };
        // Only a terminal planner holds it; untagged so other hashes stay.
        if let Some(tile) = self.nearest_reached {
            hash.update(b"nearest-reached");
            hash.update(&tile.x.to_le_bytes());
            hash.update(&tile.y.to_le_bytes());
        }
        hash.update(&[self.validation_step, u8::from(self.pocket_checked)]);
        if let Some((from, to, at)) = self.region_asked {
            hash.update(b"region-asked");
            for tile in [from, to] {
                hash.update(&tile.x.to_le_bytes());
                hash.update(&tile.y.to_le_bytes());
            }
            hash.update(&at.to_le_bytes());
        }
        if let Some(proof) = &self.region_pocket {
            hash.update(b"region-pocket-proof");
            hash.update(&proof.to.x.to_le_bytes());
            hash.update(&proof.to.y.to_le_bytes());
            hash.update(&proof.snapshot.navigation_stamp());
            hash.update(&[u8::from(proof.discharged)]);
        }
        if let Some(proof) = &self.region_proof {
            hash.update(b"region-endpoint-proof");
            hash.update(&proof.from.x.to_le_bytes());
            hash.update(&proof.from.y.to_le_bytes());
            hash.update(&proof.to.x.to_le_bytes());
            hash.update(&proof.to.y.to_le_bytes());
            hash.update(&proof.stamp);
            hash.update(&[match proof.reachable {
                RegionReachability::Unknown => 0,
                RegionReachability::Unreachable => 1,
                RegionReachability::Connected => 2,
                RegionReachability::Straight => 3,
            }]);
        }
        hash.update(&[u8::from(self.guidance_checked)]);
        hash.update(&[
            u8::from(self.marching),
            u8::from(self.corridor_used),
            self.look as u8,
        ]);
        if self.road_pending {
            hash.update(b"corridor-pending");
        }
        self.road.update_hash(hash);
        hash_usize(hash, self.guidance.len());
        for tile in &self.guidance {
            hash.update(&tile.x.to_le_bytes());
            hash.update(&tile.y.to_le_bytes());
        }
        hash.update(&[u8::from(self.hierarchy.is_some())]);
        if let Some(search) = &self.hierarchy {
            search.update_hash(hash);
        }
        if self.components_checked {
            hash.update(b"components-checked");
        }
        if let Some(resolution) = &self.resolution {
            resolution.update_hash(hash);
        }
        // Reverse flood state affects future bounded work and replay.
        hash.update(&[u8::from(self.pocket.is_some())]);
        if let Some(pocket) = &self.pocket {
            pocket.update_hash(hash);
        }
        hash_usize(hash, self.route_cursor);
        hash.update(&self.route_position.x.to_le_bytes());
        hash.update(&self.route_position.y.to_le_bytes());
        hash.update(&(self.peak_retained_entries as u64).to_le_bytes());
        hash.update(&[self.search.is_some() as u8]);
        if let Some(search) = &self.search {
            hash_search(search, hash);
        }
        hash.update(&[self.reconstruction.is_some() as u8]);
        if let Some(reconstruction) = &self.reconstruction {
            hash_reconstruction(reconstruction, hash);
        }
        hash.update(&[self.route_directions.is_some() as u8]);
        if let Some(route) = &self.route_directions {
            hash.update(&(route.len() as u64).to_le_bytes());
            hash.update(route);
        }
        hash.update(&(self.route_costs.len() as u64).to_le_bytes());
        for cost in &self.route_costs {
            hash.update(&cost.to_le_bytes());
        }
        match self.terminal {
            None => hash.update(&[0]),
            Some(Terminal::Complete) => hash.update(&[1]),
            Some(Terminal::InvalidDestination) => hash.update(&[2]),
            Some(Terminal::Unreachable) => hash.update(&[3]),
            Some(Terminal::SearchLimit) => hash.update(&[4]),
            Some(Terminal::Environment(error)) => hash.update(&[5, environment_error_tag(error)]),
        };
    }
}

fn hash_usize(hash: &mut blake3::Hasher, value: usize) {
    hash.update(&(value as u64).to_le_bytes());
}

fn hash_reconstruction(reconstruction: &ReconstructionState, hash: &mut blake3::Hasher) {
    hash.update(&reconstruction.current.x.to_le_bytes());
    hash.update(&reconstruction.current.y.to_le_bytes());
    hash.update(&(reconstruction.reverse_tiles.len() as u64).to_le_bytes());
    for tile in &reconstruction.reverse_tiles {
        hash.update(&tile.x.to_le_bytes());
        hash.update(&tile.y.to_le_bytes());
    }
    match reconstruction.phase {
        ReconstructionPhase::Backtrace => {
            hash.update(&[0]);
        }
        ReconstructionPhase::Convert { next_index } => {
            hash.update(&[1]);
            hash_usize(hash, next_index);
        }
    };
    hash.update(&(reconstruction.directions.len() as u64).to_le_bytes());
    hash.update(&reconstruction.directions);
    hash.update(&(reconstruction.costs.len() as u64).to_le_bytes());
    for cost in &reconstruction.costs {
        hash.update(&cost.to_le_bytes());
    }
}

fn hash_search(search: &SearchState, hash: &mut blake3::Hasher) {
    hash.update(&(search.open.len() as u64).to_le_bytes());
    let mut open = SetDigest::default();
    for node in search.open.iter() {
        open.add(node.tile, node.total, node.cost);
    }
    open.update_hash(hash);
    hash.update(&(search.records.len() as u64).to_le_bytes());
    let mut records = SetDigest::default();
    for (tile, record) in search.records.iter() {
        records.add_pair(tile, record.bits());
    }
    records.update_hash(hash);
    match search.active {
        None => {
            hash.update(&[0]);
        }
        Some(active) => {
            hash.update(&[1, active.next_neighbor]);
            hash.update(&active.cost.to_le_bytes());
            hash.update(&active.tile.x.to_le_bytes());
            hash.update(&active.tile.y.to_le_bytes());
        }
    };
}

#[cfg(test)]
mod tests {
    use super::{SetDigest, hash_usize};
    use aoe_core::TileCoord;
    use std::collections::HashSet;

    type Entry = (TileCoord, u64, u64);

    fn digest(entries: &[Entry]) -> u128 {
        let mut digest = SetDigest::default();
        for &(tile, value, last) in entries {
            digest.add(tile, value, last);
        }
        digest.0
    }

    /// What a search retains: neighbouring tiles with small, similar numbers.
    fn neighbours() -> Vec<Entry> {
        (0..1_024_i32)
            .map(|n| (TileCoord::new(n % 32, n / 32), n as u64 / 7, n as u64 / 5))
            .collect()
    }

    #[test]
    fn a_set_has_one_digest_in_any_order() {
        let entries = neighbours();
        let expected = digest(&entries);
        let mut other = entries.clone();
        other.reverse();
        assert_eq!(digest(&other), expected);
        other.rotate_left(333);
        assert_eq!(digest(&other), expected);
    }

    #[test]
    fn every_single_bit_and_every_exchange_changes_the_digest() {
        let entries = neighbours();
        let mut seen = HashSet::from([digest(&entries)]);
        let mut fresh = |changed: &[Entry], what: String| {
            assert!(seen.insert(digest(changed)), "{what}");
        };
        for at in [0, 1, 32, 500, 1_023] {
            for bit in 0..32 {
                let mut changed = entries.clone();
                changed[at].0.x ^= 1 << bit;
                fresh(&changed, format!("bit {bit} of x of entry {at}"));
                let mut changed = entries.clone();
                changed[at].0.y ^= 1 << bit;
                fresh(&changed, format!("bit {bit} of y of entry {at}"));
            }
            for bit in 0..64 {
                let mut changed = entries.clone();
                changed[at].1 ^= 1 << bit;
                fresh(&changed, format!("bit {bit} of the value of entry {at}"));
                let mut changed = entries.clone();
                changed[at].2 ^= 1 << bit;
                fresh(&changed, format!("bit {bit} of the last of entry {at}"));
            }
        }
        // The sums of the parts stay the same: only the pairing changes.
        for step in [7, 32, 64, 100] {
            for at in 0..200 {
                let mut changed = entries.clone();
                let (a, b) = (changed[at].1, changed[at + step].1);
                changed[at].1 = b;
                changed[at + step].1 = a;
                fresh(
                    &changed,
                    format!("the values of {at} and {} exchanged", at + step),
                );
            }
        }
        // One up, one down.
        for at in 0..200 {
            let mut changed = entries.clone();
            changed[at].1 += 1;
            changed[at + 300].1 -= 1;
            fresh(&changed, format!("{at} up, {} down", at + 300));
        }
    }

    #[test]
    fn usize_hash_encoding_has_a_fixed_u64_width() {
        let mut actual = blake3::Hasher::new();
        hash_usize(&mut actual, 0x0102_0304);
        assert_eq!(actual.finalize(), blake3::hash(&[4, 3, 2, 1, 0, 0, 0, 0]));
    }
}
