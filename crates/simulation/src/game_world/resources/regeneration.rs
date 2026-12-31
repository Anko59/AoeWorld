//! Sparse, deterministic work at cut forest edges and depleted fishing sites.
use super::{GameWorld, PreparedResourceDepletion};
use crate::Terrain;
use crate::game_world::economy::WorkTarget;
use aoe_core::{TileCoord, TileRect, WorldRect};
use aoe_map::{Depletion, ObjectKind, ResourceNode, ResourceOverlay, ResourceOverlaySnapshot};
use std::collections::{BTreeMap, BTreeSet};

/// A felled tree's patch stays quiet this long before the cut edge regrows
/// (#2170: regrowth was too fast and occasionally trapped units). Fifteen
/// game minutes is deliberately over the owner's ten-minute floor: a villager
/// crew has time to leave a clearing, and a felled woodlot does not bounce
/// back inside one short cycle of work.
const FOREST_QUIET_SECONDS: u64 = 900;
/// A unit that can walk further than this many tiles from a new tree (without
/// crossing it) is not in a pocket the tree could seal.
const POCKET_CLEARANCE: i32 = 3;
const TREE_GROWTH_SECONDS: u64 = 120;
const TREE_GROWTH_WOOD: u16 = 10;
/// Forage bushes and fish shoals that nobody gathers regain this much food a
/// minute, up to their starting amount. Owner wants territory food management
/// to pay more than farm spam. Halved with the longer emptied-site delay
/// (#2170): at 6/min a bush was whole again ~20 minutes after emptying.
const REGROWTH_FOOD_PER_MINUTE: u16 = 3;
/// A site emptied to zero waits this many minutes before it regrows from zero:
/// fifteen game minutes, the same floor as the forest quiet period above,
/// so no emptied site re-blocks its tile within ten minutes of emptying.
const REGROWTH_DELAY_MINUTES: u64 = 15;
/// Regrowth comes in one-minute steps; every gather restarts the step.
const REGROWTH_STEP_SECONDS: u64 = 60;

mod turns;

#[derive(Clone, Debug, Default)]
pub(crate) struct ResourceRecovery {
    due: BTreeSet<(u64, u64)>,
    scheduled: BTreeMap<u64, u64>,
    trees_felled: u64,
}

impl ResourceRecovery {
    pub(crate) fn ready(&self, tick: u64) -> bool {
        self.next_deadline().is_some_and(|due| due <= tick)
    }

    pub(super) fn next_deadline(&self) -> Option<u64> {
        self.due.first().map(|&(due, _)| due)
    }

    fn schedule(&mut self, id: u64, due: u64) {
        if let std::collections::btree_map::Entry::Vacant(entry) = self.scheduled.entry(id) {
            entry.insert(due);
            self.due.insert((due, id));
        }
    }

    pub(crate) fn cancel(&mut self, id: u64) {
        if let Some(due) = self.scheduled.remove(&id) {
            self.due.remove(&(due, id));
        }
    }

    fn postpone(&mut self, id: u64, due: u64) {
        if let Some(old) = self.scheduled.get_mut(&id)
            && *old < due
        {
            self.due.remove(&(*old, id));
            *old = due;
            self.due.insert((due, id));
        }
    }

    fn postpone_forest(&mut self, ids: &[u64], until: u64) {
        if ids.len() <= self.scheduled.len() {
            for &id in ids {
                self.postpone(id, until);
            }
        } else {
            let pending = self
                .scheduled
                .iter()
                .filter(|&(&id, &due)| due < until && ids.binary_search(&id).is_ok())
                .map(|(&id, _)| id)
                .collect::<Vec<_>>();
            for id in pending {
                self.postpone(id, until);
            }
        }
    }

    pub(super) fn write_snapshot(
        &self,
        snapshot: &mut ResourceOverlaySnapshot,
        tick: u64,
        hz: u32,
    ) {
        if self.due.is_empty() {
            return;
        }
        snapshot.recovery_hz = hz;
        snapshot.recovery = self
            .due
            .iter()
            .map(|&(due, id)| (due.saturating_sub(tick), id))
            .collect();
        snapshot.recovery.sort_unstable();
    }

    pub(super) fn from_snapshot(
        snapshot: &ResourceOverlaySnapshot,
        overlay: &ResourceOverlay,
        tick: u64,
        hz: u32,
    ) -> Option<Self> {
        let records = &snapshot.recovery;
        if snapshot.recovery_hz == 0
            || records.len() > overlay.changed_count()
            || records.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return None;
        }
        let mut timers = Self::default();
        for &(remaining, id) in records {
            if overlay.changed_amount(id).is_none() || timers.scheduled.contains_key(&id) {
                return None;
            }
            // A partial tick at the new rate takes a whole step to elapse.
            let remaining =
                (u128::from(remaining) * u128::from(hz)).div_ceil(u128::from(snapshot.recovery_hz));
            let remaining = u64::try_from(remaining).unwrap_or(u64::MAX);
            timers.schedule(id, tick.saturating_add(remaining));
        }
        Some(timers)
    }

    pub(crate) fn hash(&self, hash: &mut blake3::Hasher) {
        if !self.due.is_empty() {
            hash.update(b"resource recovery\0");
            hash.update(&(self.due.len() as u64).to_le_bytes());
            for &(due, id) in &self.due {
                hash.update(&due.to_le_bytes());
                hash.update(&id.to_le_bytes());
            }
        }
    }
}

fn neighbors(tile: TileCoord) -> impl Iterator<Item = TileCoord> {
    [(0, -1), (-1, 0), (1, 0), (0, 1)]
        .into_iter()
        .map(move |(dx, dy)| TileCoord::new(tile.x + dx, tile.y + dy))
}

impl GameWorld {
    /// Tree tiles opened by harvesting since the match started or restored.
    pub fn trees_felled(&self) -> u64 {
        self.economy.resource_recovery.trees_felled
    }

    fn recovery_deadline(&self, seconds: u64) -> u64 {
        self.tick
            .0
            .saturating_add(seconds * u64::from(self.config.tick_hz))
    }

    pub(super) fn update_resource_recovery(
        &self,
        timers: &mut ResourceRecovery,
        node: ResourceNode,
        change: Depletion,
    ) {
        match node.object {
            ObjectKind::Tree if change.became_nonblocking => {
                timers.trees_felled = timers.trees_felled.saturating_add(1);
                let quiet = self.recovery_deadline(FOREST_QUIET_SECONDS);
                timers.cancel(node.id);
                if self.has_tree_seed(node.tile, None) {
                    timers.schedule(node.id, quiet);
                }
                // The prepared snapshot and the live commit examine opposite
                // sides of the mutation. Exclude the felled seed in both.
                for tile in neighbors(node.tile) {
                    if let Some(cut) = self.original_tree(tile)
                        && self.resource_remaining(cut.id) == Some(0)
                        && !self.has_tree_seed(tile, Some(node.tile))
                    {
                        timers.cancel(cut.id);
                    }
                }
                // A new felling restarts the quiet period across the forest,
                // including young trees and cut edges separated by clearings.
                if timers.scheduled.len() > usize::from(timers.scheduled.contains_key(&node.id))
                    && let Some(ids) = self.recovery_forest(node.tile)
                {
                    timers.postpone_forest(&ids, quiet);
                }
            }
            ObjectKind::Tree if change.added > 0 => {
                timers.cancel(node.id);
                let next_growth = self.recovery_deadline(TREE_GROWTH_SECONDS);
                if change.remaining < node.initial_amount {
                    timers.schedule(node.id, next_growth);
                }
                if change.remaining != change.added {
                    return;
                }
                for tile in neighbors(node.tile) {
                    if let Some(cut) = self.original_tree(tile)
                        && self.resource_remaining(cut.id) == Some(0)
                    {
                        // A new seed starts an unscheduled edge. A scheduled
                        // edge has had continuous access to a seed.
                        timers.schedule(cut.id, next_growth);
                    }
                }
            }
            ObjectKind::ForageBush | ObjectKind::ShoreFish | ObjectKind::DeepFish
                if change.removed > 0 || change.added > 0 =>
            {
                // Every gather restarts the regrowth step, so a site under
                // gathering does not regrow. An emptied site waits the delay.
                timers.cancel(node.id);
                if change.became_nonblocking {
                    timers.schedule(node.id, self.recovery_deadline(REGROWTH_DELAY_MINUTES * 60));
                } else if change.remaining < node.initial_amount {
                    timers.schedule(node.id, self.recovery_deadline(REGROWTH_STEP_SECONDS));
                }
            }
            _ => {}
        }
    }

    /// Resolve the original tree on this tile, including starting-kit woods.
    /// An exhausted tree still has a node with zero stock.
    fn original_tree(&self, tile: TileCoord) -> Option<ResourceNode> {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return None;
        };
        generator
            .object_at(tile)
            .or_else(|| overlay.starting_nodes_in(tile, tile).next())
            .filter(|node| node.object == ObjectKind::Tree)
    }

    fn has_tree_seed(&self, tile: TileCoord, excluded: Option<TileCoord>) -> bool {
        neighbors(tile).any(|tile| {
            Some(tile) != excluded
                && self.original_tree(tile).is_some_and(|tree| {
                    self.resource_remaining(tree.id)
                        .is_some_and(|amount| amount > 0)
                })
        })
    }

    pub(crate) fn advance_resource_recovery(
        &mut self,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
    ) {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return;
        };
        let recovery = &self.economy.resource_recovery;
        let due = recovery.taking_turns(self.tick.0, u64::from(self.config.tick_hz));
        // Take the seed decision for the whole batch before adding any new
        // trees. Keep viable work queued so each persisted mutation also
        // includes the other deadlines from this batch.
        let (ready, finished): (Vec<_>, Vec<_>) =
            crate::game_world::office::worker::map_due(&due, |&id| {
                let node = overlay
                    .resource_by_id_with_cancel(generator, id, &|| false)
                    .ok()
                    .flatten()
                    .filter(|node| self.can_recover_resource(*node));
                (id, node)
            })
            .into_iter()
            .partition(|(_, node)| node.is_some());
        for (id, _) in finished {
            self.economy.resource_recovery.cancel(id);
        }
        let mut worked_forests = BTreeMap::new();
        self.closing_together(|world| {
            for node in ready.into_iter().filter_map(|(_, node)| node) {
                if node.object == ObjectKind::Tree
                    && world.defer_worked_forest(node, &mut worked_forests)
                {
                    continue;
                }
                world.recover_resource(node, sink);
            }
        });
    }

    fn defer_worked_forest(
        &mut self,
        node: ResourceNode,
        worked: &mut BTreeMap<u64, bool>,
    ) -> bool {
        if self.economy.gatherers.is_empty() {
            return false;
        }
        let Some(ids) = self.recovery_forest(node.tile) else {
            self.defer_resource_recovery(node.id, TREE_GROWTH_SECONDS);
            return true;
        };
        *worked.entry(ids[0]).or_insert_with(|| {
            // A job keeps its source reservation throughout the delivery
            // route and during an unwatched trip.
            let active = ids
                .iter()
                .any(|&id| self.economy.gatherers.count_target(WorkTarget::Node(id)) != 0);
            if active {
                let until = self.recovery_deadline(FOREST_QUIET_SECONDS);
                self.economy.resource_recovery.postpone_forest(&ids, until);
            }
            active
        })
    }

    fn can_recover_resource(&self, node: ResourceNode) -> bool {
        match node.object {
            ObjectKind::Tree => self.resource_remaining(node.id).is_some_and(|remaining| {
                if remaining == 0 {
                    self.has_tree_seed(node.tile, None)
                } else {
                    // Only established seedlings have a growth timer.
                    remaining < node.initial_amount
                }
            }),
            // An emptied site (zero) regrows from zero after its delay.
            ObjectKind::ForageBush | ObjectKind::ShoreFish | ObjectKind::DeepFish => self
                .resource_remaining(node.id)
                .is_some_and(|amount| amount < node.initial_amount),
            _ => false,
        }
    }

    fn defer_resource_recovery(&mut self, id: u64, seconds: u64) {
        let due = self.recovery_deadline(seconds);
        let recovery = &mut self.economy.resource_recovery;
        recovery.cancel(id);
        recovery.schedule(id, due);
    }

    /// Check exit reservations only at the regrowth site. Neighbours block
    /// regrowth through actual footprints and foundations, not their exits.
    fn regrowth_site_blocked(&self, tile: TileCoord) -> bool {
        if self.tile_reserved_by_building(tile) {
            return true;
        }
        for dy in -1..=1 {
            for dx in -1..=1 {
                let near = TileCoord::new(tile.x + dx, tile.y + dy);
                if near.x < 0
                    || near.y < 0
                    || near.x >= self.config.width_tiles
                    || near.y >= self.config.height_tiles
                {
                    continue;
                }
                if self.rect_has_unit(TileRect::new(near, TileCoord::new(near.x + 1, near.y + 1)))
                    || self.living_animal_at(near)
                    || self.destination_tile_reserved(near)
                    || (near != tile && self.tile_has_building_or_foundation(near))
                {
                    return true;
                }
            }
        }
        false
    }

    fn tree_site_free(&self, tile: TileCoord) -> bool {
        if !self.recovery_site_free(tile) {
            return false;
        }
        let tile_rect = TileRect::from_xywh(tile.x, tile.y, 1, 1);
        let Ok(cell) = WorldRect::from_tiles(tile_rect) else {
            return false;
        };
        let nearby = TileRect::new(
            TileCoord::new((tile.x - 1).max(0), (tile.y - 1).max(0)),
            TileCoord::new(
                (tile.x + 2).min(self.config.width_tiles),
                (tile.y + 2).min(self.config.height_tiles),
            ),
        );
        !self.query_standing(nearby).0.into_iter().any(|unit| {
            let radius = i64::from(unit.kind.terrain_radius());
            let dx = i64::from(unit.position.x)
                - i64::from(unit.position.x.clamp(cell.min.x, cell.max.x));
            let dy = i64::from(unit.position.y)
                - i64::from(unit.position.y.clamp(cell.min.y, cell.max.y));
            dx * dx + dy * dy < radius * radius
        }) && !self.tree_would_seal_units(tile)
    }

    /// True when a tree on `tile` would leave a unit within two tiles in a
    /// closed pocket whose only way out was `tile`. A flood fill over
    /// passable tiles (candidate excluded) from each such unit's tile either
    /// leaves the box `POCKET_CLEARANCE` tiles around the candidate (open
    /// ground) or exhausts; an exhausted region that touched the candidate
    /// would be sealed by it. The box bounds the fill to 49 tiles.
    fn tree_would_seal_units(&self, tile: TileCoord) -> bool {
        let reach = TileRect::new(
            TileCoord::new((tile.x - 2).max(0), (tile.y - 2).max(0)),
            TileCoord::new(
                (tile.x + 3).min(self.config.width_tiles),
                (tile.y + 3).min(self.config.height_tiles),
            ),
        );
        let starts = self
            .query_standing(reach)
            .0
            .into_iter()
            .map(|unit| unit.position.tile_floor())
            .collect::<BTreeSet<_>>();
        let mut checked = BTreeSet::new();
        for start in starts {
            if checked.contains(&start) || start == tile {
                continue;
            }
            let mut seen = BTreeSet::from([start]);
            let mut queue = std::collections::VecDeque::from([start]);
            let (mut touched, mut escaped) = (false, false);
            while let Some(at) = queue.pop_front() {
                if (at.x - tile.x).abs().max((at.y - tile.y).abs()) > POCKET_CLEARANCE {
                    escaped = true;
                    break;
                }
                for next in neighbors(at) {
                    if next == tile {
                        touched = true;
                    } else if self.tile_passable(next) && seen.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
            if !escaped && touched {
                return true;
            }
            // Open ground, or a closed region the tree never touches.
            checked.extend(seen);
        }
        false
    }

    fn recover_resource(
        &mut self,
        node: ResourceNode,
        sink: &mut impl FnMut(&PreparedResourceDepletion<'_>) -> bool,
    ) {
        let tree = node.object == ObjectKind::Tree;
        let seconds = if tree {
            TREE_GROWTH_SECONDS
        } else {
            REGROWTH_STEP_SECONDS
        };
        // A new tree also needs clearance for its blocking footprint.
        let new_tree = tree && self.resource_remaining(node.id) == Some(0);
        if self.regrowth_site_blocked(node.tile) || (new_tree && !self.tree_site_free(node.tile)) {
            self.route_metrics.regrowth_deferred += 1;
            self.defer_resource_recovery(node.id, seconds);
            return;
        }
        let Terrain::Map { overlay, .. } = &self.terrain else {
            return;
        };
        let amount = if tree {
            TREE_GROWTH_WOOD
        } else {
            REGROWTH_FOOD_PER_MINUTE
        };
        let Ok(Some(depletion)) = overlay.plan_regeneration(node, amount) else {
            self.economy.resource_recovery.cancel(node.id);
            return;
        };
        let transaction = PreparedResourceDepletion {
            previous_revision: overlay.revision(),
            world: self,
            depletion,
            node,
        };
        if !sink(&transaction) {
            self.defer_resource_recovery(node.id, seconds);
            return;
        }
        let change = transaction.commit();
        self.economy.depletions.push(change);
    }
}
