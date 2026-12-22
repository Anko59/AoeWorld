use crate::{MapChunkGenerator, ResourceNode};
use aoe_core::{TileCoord, TileRect};
use std::collections::BTreeMap;

mod bridges;
mod navigation;
mod snapshot;
mod starting;
pub use snapshot::{RESOURCE_OVERLAY_SCHEMA_VERSION, ResourceChange, ResourceOverlaySnapshot};

/// Logical entry limit; allocator overhead is not included in this count.
/// Every depleted node keeps its entry, so the count only grows: 100 seats
/// exhaust about 5 trees a second, which filled 65,536 in about 3.5 hours.
/// 2^20 entries (about 24 MiB) last over 50 hours of such a match.
pub const MAX_RESOURCE_OVERLAY_CHANGES: usize = 1 << 20;
/// Allow a complete kit of up to 33 nodes for each village, even on bare ground.
pub const MAX_STARTING_NODES: usize = 501 * 33;
/// Starting resource identities begin here (`ResourceNode::starting`).
const STARTING_IDS: u64 = 1 << 37;
/// Building collision tiles the overlay holds at once (towns, houses, walls).
/// The simulation's building capacity is the real bound (at most 16 tiles a
/// building: 501 seats x 8,192 buildings); this ceiling only keeps the set
/// finite. 4,096 filled at about 100 buildings per seat in a 100-seat match.
pub const MAX_OBSTACLE_TILES: u64 = 1 << 26;
/// The largest footprint one building may add.
pub const MAX_FOOTPRINT_TILES: u64 = 4_096;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ResourceOverlay {
    remaining: BTreeMap<u64, u16>,
    starting_count: usize,
    starting_chunks: BTreeMap<(i32, i32), Vec<u64>>,
    // One bit per tile in each 8x8 cell with changes. This only rules out
    // empty tiles, never decides the order of the amount records.
    changed_tiles: crate::FastMap<u32, u64>,
    revision: u64,
    replenished: u64,
    navigation_state: Box<navigation::CollisionState>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Depletion {
    pub id: u64,
    pub removed: u16,
    pub added: u16,
    pub remaining: u16,
    pub became_nonblocking: bool,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ResourceOverlayError {
    #[error("resource does not exist in this map")]
    UnknownResource,
    #[error("resource overlay has reached its changed-resource limit")]
    Capacity,
    #[error("resource overlay revision is exhausted")]
    RevisionExhausted,
    #[error("resource overlay snapshot is invalid")]
    InvalidSnapshot,
    #[error("resource overlay belongs to a different immutable map")]
    WrongMap,
    #[error("resource terrain could not be read: {0}")]
    Environment(#[from] crate::EnvironmentPageError),
}

impl ResourceOverlay {
    /// One shared empty overlay. `default()` allocates its collision table
    /// (65 reference counts and three boxes); route searches over water and
    /// static portals asked for one per probed edge or chunk.
    pub fn empty() -> &'static Self {
        static EMPTY: std::sync::LazyLock<ResourceOverlay> =
            std::sync::LazyLock::new(ResourceOverlay::default);
        &EMPTY
    }

    /// Transient building collision, reconstructed by the simulation on start.
    /// It is separate from resource revisions and their persisted snapshots.
    pub fn add_footprint(&mut self, rect: TileRect) -> Result<(), ResourceOverlayError> {
        let area = u64::try_from(rect.width())
            .unwrap_or(u64::MAX)
            .saturating_mul(u64::try_from(rect.height()).unwrap_or(u64::MAX));
        if rect.min.x < 0
            || rect.min.y < 0
            || area == 0
            || area > MAX_FOOTPRINT_TILES
            || (self.navigation_state.obstacles.len() as u64)
                .saturating_add(self.bridge_tile_count() as u64)
                .saturating_add(area)
                > MAX_OBSTACLE_TILES
        {
            return Err(ResourceOverlayError::Capacity);
        }
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let tile = TileCoord::new(x, y);
                if self.navigation_state.obstacles.insert(tile) {
                    self.navigation_toggle(tile, 1, 0);
                }
            }
        }
        Ok(())
    }

    /// Remove collision when a building is cancelled or destroyed.
    pub fn remove_footprint(&mut self, rect: TileRect) {
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let tile = TileCoord::new(x, y);
                if self.navigation_state.obstacles.remove(&tile) {
                    self.navigation_toggle(tile, 1, 0);
                }
            }
        }
    }

    pub fn blocks_tile(&self, tile: TileCoord) -> bool {
        self.collision_blocks_tile(tile)
    }

    /// Startup insertion is part of the initial snapshot, not a depletion revision.
    pub fn insert_starting_resource(
        &mut self,
        terrain: &MapChunkGenerator,
        node: ResourceNode,
    ) -> Result<(), ResourceOverlayError> {
        // Count distinct identities as we store them. Recounting all earlier
        // villages here makes both creation and restore quadratic in kit size.
        if self.starting_count >= MAX_STARTING_NODES
            || self.remaining.len() >= MAX_RESOURCE_OVERLAY_CHANGES
        {
            return Err(ResourceOverlayError::Capacity);
        }
        if ResourceNode::starting_from_id(node.id) != Some(node)
            || self.remaining.contains_key(&node.id)
            || self.blocks_tile(node.tile)
            || !terrain
                .tile_and_node_with_cancel(node.tile, &|| false)?
                .is_some_and(|(tile, object)| tile.passable && object.is_none())
        {
            return Err(ResourceOverlayError::InvalidSnapshot);
        }
        self.store_amount(node.id, node.initial_amount);
        self.navigation_toggle(node.tile, 3, node.id);
        Ok(())
    }

    pub fn starting_nodes(&self) -> impl Iterator<Item = ResourceNode> + '_ {
        self.remaining
            .range(STARTING_IDS..)
            .filter_map(|(id, _)| ResourceNode::starting_from_id(*id))
    }

    fn starting_chunk(at: TileCoord) -> (i32, i32) {
        (
            at.y.div_euclid(crate::CHUNK_TILES),
            at.x.div_euclid(crate::CHUNK_TILES),
        )
    }

    /// The saved identities are family-major. Keep their order within
    /// a block, including exhausted first entries on a shared tile.
    /// Empty local blocks cost one lookup independent of the number of
    /// rows, resource kinds, visual families and harvested nodes.
    pub fn starting_nodes_in(
        &self,
        min: TileCoord,
        max: TileCoord,
    ) -> impl Iterator<Item = ResourceNode> + '_ {
        let low = Self::starting_chunk(min);
        let high = Self::starting_chunk(max);
        let mut found = Vec::new();
        let mut take = |ids: &[u64]| {
            found.extend(
                ids.iter()
                    .filter_map(|&id| ResourceNode::starting_from_id(id))
                    .filter(|n| {
                        (min.x..=max.x).contains(&n.tile.x) && (min.y..=max.y).contains(&n.tile.y)
                    }),
            );
        };
        if low == high {
            if let Some(ids) = self.starting_chunks.get(&low) {
                take(ids);
            }
        } else if min.x <= max.x && min.y <= max.y {
            for (&(_, cx), ids) in self.starting_chunks.range(low..=high) {
                if (low.1..=high.1).contains(&cx) {
                    take(ids);
                }
            }
            found.sort_unstable_by_key(|n| n.id);
        }
        found.into_iter()
    }

    pub fn resource_by_id_with_cancel(
        &self,
        terrain: &MapChunkGenerator,
        id: u64,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<ResourceNode>, crate::EnvironmentPageError> {
        if cancelled() {
            return Err(crate::EnvironmentPageError::Cancelled);
        }
        if let Some(node) = ResourceNode::starting_from_id(id) {
            return Ok(self.remaining.contains_key(&id).then_some(node));
        }
        terrain.resource_by_id_with_cancel(id, cancelled)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn change_bit(tile: TileCoord) -> (u32, u64) {
        let (x, y) = (tile.x as u32, tile.y as u32);
        ((x >> 3) | ((y >> 3) << 15), 1 << ((y & 7) * 8 + (x & 7)))
    }

    fn store_amount(&mut self, id: u64, remaining: u16) {
        // Amounts, including zero and regrown stock, are never removed.
        if self.remaining.insert(id, remaining).is_none() {
            let tile = TileCoord::new(
                ((id >> 1) & 0x3_ffff) as i32,
                ((id >> 19) & 0x3_ffff) as i32,
            );
            if id >= STARTING_IDS {
                self.starting_count += 1;
                let ids = self
                    .starting_chunks
                    .entry(Self::starting_chunk(tile))
                    .or_default();
                let at = ids.partition_point(|&known| known < id);
                ids.insert(at, id);
            }
            let (cell, bit) = Self::change_bit(tile);
            *self.changed_tiles.entry(cell).or_default() |= bit;
        }
    }

    /// Does this tile have a recorded amount for any resource identity?
    pub fn has_changed_resource(&self, tile: TileCoord) -> bool {
        let (cell, bit) = Self::change_bit(tile);
        self.changed_tiles
            .get(&cell)
            .is_some_and(|bits| bits & bit != 0)
    }

    /// Sparse mutable amount without resolving immutable terrain or pages.
    pub fn changed_amount(&self, id: u64) -> Option<u16> {
        self.remaining.get(&id).copied()
    }

    pub fn remaining(&self, terrain: &MapChunkGenerator, id: u64) -> Option<u16> {
        // Every changed amount belongs to a node that resolved when it was
        // recorded (depletion, starting insertion and snapshot restore all
        // resolve it first) and terrain is immutable, so the recorded amount
        // is the answer without decoding the node's page again.
        if let Some(&amount) = self.remaining.get(&id) {
            return Some(amount);
        }
        self.resource_by_id_with_cancel(terrain, id, &|| false)
            .ok()
            .flatten()
            .map(|node| node.initial_amount)
    }

    pub fn blocks(&self, terrain: &MapChunkGenerator, id: u64) -> bool {
        self.remaining(terrain, id).is_some_and(|amount| amount > 0)
    }

    /// Whether an already resolved node still has resources to gather.
    /// Fish remain available even though they never block movement.
    pub fn resource_available(&self, node: ResourceNode) -> bool {
        // Most nodes were never touched: one bit of their tile says so.
        if !self.has_changed_resource(node.tile) {
            return node.initial_amount > 0;
        }
        self.changed_amount(node.id).unwrap_or(node.initial_amount) > 0
    }

    /// Navigation/placement collision for an already resolved resource.
    /// Fish never block; gather targets use `resource_available` instead.
    /// Avoids resolving a provider-backed tile again after validation.
    pub fn blocks_node(&self, node: ResourceNode) -> bool {
        self.collision_blocks_node(node)
    }

    pub fn deplete(
        &mut self,
        terrain: &MapChunkGenerator,
        id: u64,
        requested: u16,
    ) -> Result<Depletion, ResourceOverlayError> {
        let depletion = self.plan_depletion(terrain, id, requested)?;
        self.apply_depletion(&depletion);
        Ok(depletion)
    }

    /// Validates a depletion without changing the overlay, so a caller can
    /// decide whether to commit it without cloning the overlay first.
    pub fn plan_depletion(
        &self,
        terrain: &MapChunkGenerator,
        id: u64,
        requested: u16,
    ) -> Result<Depletion, ResourceOverlayError> {
        let node = self
            .resource_by_id_with_cancel(terrain, id, &|| false)?
            .ok_or(ResourceOverlayError::UnknownResource)?;
        self.plan_resolved_depletion(node, requested)
    }

    pub fn plan_resolved_depletion(
        &self,
        node: ResourceNode,
        requested: u16,
    ) -> Result<Depletion, ResourceOverlayError> {
        let id = node.id;
        let previous = self
            .remaining
            .get(&id)
            .copied()
            .unwrap_or(node.initial_amount);
        let removed = previous.min(requested);
        let remaining = previous - removed;
        let became_nonblocking = previous > 0 && remaining == 0;
        let mut revision = self.revision;
        if removed > 0 {
            if !self.remaining.contains_key(&id)
                && self.remaining.len() >= MAX_RESOURCE_OVERLAY_CHANGES
            {
                return Err(ResourceOverlayError::Capacity);
            }
            revision = revision
                .checked_add(1)
                .ok_or(ResourceOverlayError::RevisionExhausted)?;
        }
        Ok(Depletion {
            id,
            removed,
            added: 0,
            remaining,
            became_nonblocking,
            revision,
        })
    }

    /// Plans a stock increase on an existing depleted node. The caller owns
    /// ecological eligibility and occupancy checks; the overlay owns stock and
    /// revision limits.
    pub fn plan_regeneration(
        &self,
        node: ResourceNode,
        requested: u16,
    ) -> Result<Option<Depletion>, ResourceOverlayError> {
        let Some(previous) = self.changed_amount(node.id) else {
            return Ok(None);
        };
        let added = requested.min(node.initial_amount.saturating_sub(previous));
        if added == 0 {
            return Ok(None);
        }
        self.replenished
            .checked_add(u64::from(added))
            .ok_or(ResourceOverlayError::RevisionExhausted)?;
        Ok(Some(Depletion {
            id: node.id,
            removed: 0,
            added,
            remaining: previous + added,
            became_nonblocking: false,
            revision: self
                .revision
                .checked_add(1)
                .ok_or(ResourceOverlayError::RevisionExhausted)?,
        }))
    }

    /// Applies an amount change planned on this same overlay.
    pub fn apply_depletion(&mut self, depletion: &Depletion) {
        if depletion.became_nonblocking
            || (depletion.added > 0 && depletion.remaining == depletion.added)
        {
            let id = depletion.id;
            let tile = TileCoord::new(
                ((id >> 1) & 0x3_ffff) as i32,
                ((id >> 19) & 0x3_ffff) as i32,
            );
            self.navigation_toggle(
                tile,
                if ResourceNode::starting_from_id(id).is_some() {
                    3
                } else {
                    2
                },
                id,
            );
        }
        if depletion.removed > 0 || depletion.added > 0 {
            self.replenished += u64::from(depletion.added);
            self.store_amount(depletion.id, depletion.remaining);
            self.revision = depletion.revision;
        }
    }

    pub fn changed(&self) -> impl Iterator<Item = (u64, u16)> + '_ {
        self.remaining.iter().map(|(id, amount)| (*id, *amount))
    }

    pub fn changed_count(&self) -> usize {
        self.remaining.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ResourceNode;

    pub(super) fn resource() -> (MapChunkGenerator, ResourceNode) {
        let terrain = MapChunkGenerator::new([3; 32], 1, 128);
        let node = (0..4)
            .flat_map(|y| {
                let terrain = terrain.clone();
                (0..4).flat_map(move |x| terrain.chunk(x, y).expect("fixture chunk").resources)
            })
            .next()
            .expect("test terrain resource");
        (terrain, node)
    }

    #[test]
    fn depletion_saturates_and_changes_collision_once() {
        let (terrain, node) = resource();
        assert_eq!(terrain.resource_by_id(node.id), Some(node));
        let mut overlay = ResourceOverlay::default();
        let first = overlay
            .deplete(&terrain, node.id, node.initial_amount - 1)
            .expect("resource");
        assert_eq!(first.remaining, 1);
        assert!(!first.became_nonblocking);
        let final_depletion = overlay.deplete(&terrain, node.id, 100).expect("resource");
        assert_eq!(final_depletion.removed, 1);
        assert!(final_depletion.became_nonblocking);
        assert!(!overlay.blocks(&terrain, node.id));
        let exhausted = overlay.deplete(&terrain, node.id, 1).expect("resource");
        assert_eq!(exhausted.removed, 0);
        assert!(!exhausted.became_nonblocking);
        assert_eq!(overlay.revision(), 2);
    }

    #[test]
    fn invalid_resources_cannot_create_overlay_state() {
        let (terrain, _) = resource();
        let mut overlay = ResourceOverlay::default();
        assert_eq!(
            overlay.deplete(&terrain, u64::MAX, 1),
            Err(ResourceOverlayError::UnknownResource)
        );
        assert_eq!(overlay.revision(), 0);
    }
}
