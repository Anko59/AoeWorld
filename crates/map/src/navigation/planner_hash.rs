use super::{ReconstructionPhase, ReconstructionState, RoutePlanner, SearchState, Terminal};
use crate::{EnvironmentPageError, RegionReachability};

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
    for node in search.open.ordered() {
        hash.update(&node.total.to_le_bytes());
        hash.update(&node.cost.to_le_bytes());
        hash.update(&node.tile.x.to_le_bytes());
        hash.update(&node.tile.y.to_le_bytes());
    }
    hash.update(&(search.records.len() as u64).to_le_bytes());
    let mut records = search.records.iter().collect::<Vec<_>>();
    records.sort_unstable_by_key(|(tile, _)| *tile);
    for (tile, record) in records {
        hash.update(&tile.x.to_le_bytes());
        hash.update(&tile.y.to_le_bytes());
        hash.update(&record.cost().to_le_bytes());
        match record.parent(tile) {
            None => {
                hash.update(&[0]);
            }
            Some(parent) => {
                hash.update(&[1]);
                hash.update(&parent.x.to_le_bytes());
                hash.update(&parent.y.to_le_bytes());
            }
        };
    }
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
    use super::hash_usize;

    #[test]
    fn usize_hash_encoding_has_a_fixed_u64_width() {
        let mut actual = blake3::Hasher::new();
        hash_usize(&mut actual, 0x0102_0304);
        assert_eq!(actual.finalize(), blake3::hash(&[4, 3, 2, 1, 0, 0, 0, 0]));
    }
}
