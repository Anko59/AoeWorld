//! Shared tile legs (`hierarchy/answers/legs.rs`): a fresh leg is answered
//! by the same leg another order searched in an earlier tick on the same
//! ground, and a leg searched here is kept for later orders.
use super::reconstruction::{ReconstructionPhase, ReconstructionState};
use super::{RoutePlanner, RouteTerrain, Terminal};
use crate::ResourceOverlay;
use crate::navigation::hierarchy::{LegKey, SharedLeg};
use aoe_core::TileCoord;

/// A leg cheaper than this is searched again: checking a kept one would
/// cost about as much.
const SHARED_LEG_WORK: u32 = 1_024;

/// The leg being searched: its key, the planner's work when it began, the
/// box of tiles its search touched once it ended, and the leg it found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct LegShare {
    key: LegKey,
    work: u32,
    bounds: Option<(TileCoord, TileCoord)>,
    leg: Option<SharedLeg>,
}

impl RoutePlanner {
    /// At the start of a leg: joins the kept leg of an earlier tick to the
    /// planned route and returns true, or notes that this leg may be kept.
    pub(super) fn answer_shared_leg(
        &mut self,
        terrain: &dyn RouteTerrain,
        overlay: &ResourceOverlay,
    ) -> Result<bool, Terminal> {
        self.leg_share = None;
        let Some((answers, tick, view)) = terrain.shared_legs() else {
            return Ok(false);
        };
        // A proof snapshot or a portal search changes what the leg reads.
        if self.resolution.is_some() || self.reconstruction.is_some() {
            return Ok(false);
        }
        let key = (
            view,
            self.leg_origin,
            self.leg_target(),
            self.provisional_map_leg(terrain),
        );
        let Some(leg) = answers
            .leg(&key, tick, overlay)
            .filter(|leg| !leg.directions.is_empty())
        else {
            self.leg_share = Some(Box::new(LegShare {
                key,
                work: self.work,
                bounds: None,
                leg: None,
            }));
            return Ok(false);
        };
        // Charged as the steps it joins, as a reconstruction is.
        let steps = u32::try_from(leg.directions.len()).unwrap_or(u32::MAX);
        self.work = self.work.saturating_add(steps.max(1));
        self.include_bounds(leg.bounds.0);
        self.include_bounds(leg.bounds.1);
        self.reconstruction = Some(ReconstructionState {
            current: leg.end,
            reverse_tiles: vec![leg.end],
            phase: ReconstructionPhase::Convert { next_index: 0 },
            directions: leg.directions,
            costs: leg.costs,
        });
        self.complete_reconstruction(terrain.route_generator().is_some())?;
        Ok(true)
    }

    /// The leg's search has closed its end: notes the box it touched, when
    /// it still searches the leg it began.
    pub(super) fn note_shared_leg_end(&mut self, terrain: &dyn RouteTerrain) {
        let target = self.leg_target();
        let provisional = self.provisional_map_leg(terrain);
        let plain = self.resolution.is_none();
        let Some(share) = self.leg_share.as_deref_mut() else {
            return;
        };
        let Some(search) = self.search.as_ref() else {
            return;
        };
        if !plain
            || share.key.1 != self.leg_origin
            || share.key.2 != target
            || share.key.3 != provisional
        {
            self.leg_share = None;
            return;
        }
        let mut tiles = search.records.iter().map(|(tile, _)| tile);
        let Some(first) = tiles.next() else {
            return;
        };
        share.bounds = Some(tiles.fold((first, first), |(min, max), tile| {
            (
                TileCoord::new(min.x.min(tile.x), min.y.min(tile.y)),
                TileCoord::new(max.x.max(tile.x), max.y.max(tile.y)),
            )
        }));
    }

    /// The leg ends at `end` with the steps of `reconstruction`.
    pub(super) fn found_shared_leg(
        &mut self,
        end: TileCoord,
        reconstruction: &ReconstructionState,
    ) {
        let (work, origin) = (self.work, self.leg_origin);
        if let Some(share) = self.leg_share.as_deref_mut()
            && let Some(bounds) = share.bounds
            && share.key.1 == origin
            && end != origin
        {
            share.leg = Some(SharedLeg::new(
                end,
                reconstruction.directions.clone(),
                reconstruction.costs.clone(),
                bounds,
                work.saturating_sub(share.work),
            ));
        }
    }

    /// Keeps the leg just found for later orders, when it cost enough.
    pub(super) fn keep_shared_leg(
        &mut self,
        terrain: &dyn RouteTerrain,
        overlay: &ResourceOverlay,
    ) {
        let Some(share) = self.leg_share.take() else {
            return;
        };
        let (Some(leg), Some((answers, tick, _))) = (share.leg, terrain.shared_legs()) else {
            return;
        };
        if leg.work >= SHARED_LEG_WORK {
            answers.keep_leg(share.key, tick, overlay, leg);
        }
    }
}
