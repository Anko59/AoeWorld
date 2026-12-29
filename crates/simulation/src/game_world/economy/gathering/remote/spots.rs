//! Work spots held by parked gatherers (#1370 B2b), by duty cycle. A walking
//! gatherer stands on its spot only while it works; the rest of each trip it
//! walks to the drop-off and back and the spot is free. A parked gatherer
//! holds its site's spot for the same share of the time: a spot takes parked
//! gatherers until their shares add up to the whole. Holding it whole
//! (#1520) left a busy site's later workers without a spot, idle.
use super::*;
use aoe_core::WorldPosition;

/// A spot's share in thousandths of the time.
const WHOLE: u32 = 1_000;

/// The share of each spot held by parked gatherers, kept by the job table's
/// writes (`Gatherers::insert` and `remove`).
#[derive(Debug, Default)]
pub(crate) struct ParkedSpots {
    held: aoe_map::FastMap<(i32, i32), u32>,
}

fn duty(work: u64, walk: u64) -> u16 {
    (work * u64::from(WHOLE) / (work + walk).max(1)).clamp(1, u64::from(WHOLE)) as u16
}

impl ParkedSpots {
    /// Reprice an existing reservation without displacing another worker.
    /// On refusal the ordinary approach will release the old spot.
    pub(super) fn resize(
        &mut self,
        old: (WorldPosition, u16),
        work: u64,
        walk: u64,
    ) -> Option<(WorldPosition, u16)> {
        let (at, share) = old;
        let new = (at, duty(work, walk));
        if new.1 > share && self.load(at) + u32::from(new.1 - share) > WHOLE {
            return None;
        }
        self.replace(Some(old), Some(new));
        Some(new)
    }

    fn load(&self, at: WorldPosition) -> u32 {
        self.held.get(&(at.x, at.y)).copied().unwrap_or(0)
    }

    /// A job's spot changed from `old` to `new`.
    pub(in crate::game_world::economy::gathering) fn replace(
        &mut self,
        old: Option<(WorldPosition, u16)>,
        new: Option<(WorldPosition, u16)>,
    ) {
        if old == new {
            return;
        }
        if let Some((at, share)) = old
            && let Some(load) = self.held.get_mut(&(at.x, at.y))
        {
            *load = load.saturating_sub(u32::from(share));
            if *load == 0 {
                self.held.remove(&(at.x, at.y));
            }
        }
        if let Some((at, share)) = new {
            *self.held.entry((at.x, at.y)).or_default() += u32::from(share);
        }
    }
}

impl GameWorld {
    /// A contact spot of `task`'s resource that no walking worker holds or
    /// stands on and whose parked share leaves room for this gatherer's:
    /// its work over its whole trip, at its drop-off. With the share held.
    pub(super) fn office_work_spot(
        &mut self,
        index: usize,
        task: &GatherTask,
        work: u64,
    ) -> Option<(WorldPosition, u16)> {
        let unit = self.units[index].state;
        let points = self.static_work_positions(unit.kind, task.tile);
        let from = self.route_origin(unit.kind, unit.position).tile_floor();
        let site = (task.tile, task.kind, task.fish.is_some());
        for &at in &points.inner {
            let held = self.economy.gatherers.parked.load(at);
            if held >= WHOLE
                || self.point_reserved_by(at, unit.id, |id| !self.shares_a_spot(id))
                || self.occupied_by(index, at, true, |id| !self.shares_a_spot(id))
            {
                continue;
            }
            // An open side of a tree need not lead around it. The approach
            // must end where the first delivery will actually begin.
            let tile = at.tile_floor();
            if !unit.kind.is_naval() {
                let bucket = aoe_map::LandBucket::for_radius(unit.kind.collision_radius())?;
                if !self
                    .land_contact_way(unit.player, bucket, from, std::iter::once(tile))
                    .is_ok_and(|way| way.is_reachable())
                {
                    continue;
                }
            }
            let (_, dropoff) = self.trip_dropoff_at(&unit, site, at)?;
            let share = duty(work, self.trip_walk(&unit, dropoff)(tile));
            if held + u32::from(share) <= WHOLE {
                return Some((at, share));
            }
        }
        None
    }
}

impl GatherTask {
    /// The approach and repeated trips meet at the same spot, whether
    /// reserved remotely or reached on foot before the camera left.
    pub(in crate::game_world::economy::gathering) fn office_contact(&self) -> TileCoord {
        if self.farm.is_some() {
            // A parked farmer holds its departure tile, not the field.
            return self.tile;
        }
        self.office_spot
            .map(|(at, _)| at)
            .or(self.work_position)
            .map_or(self.tile, |at| at.tile_floor())
    }

    /// Where this worker's walk to a drop-off begins: its place at the work,
    /// which may lie far from where it parked, with a wall built between the
    /// two since. Without a place it stands at `at`, at its work or with a way
    /// there just proved.
    pub(super) fn trip_origin(&self, at: WorldPosition) -> WorldPosition {
        if self.farm.is_some() {
            return WorldPosition::from_tile_center(self.tile).unwrap_or(at);
        }
        self.office_spot.map_or(at, |(spot, _)| spot)
    }
}

impl ParkedSpots {
    pub(in crate::game_world::economy::gathering) fn storage_bytes(&self) -> usize {
        crate::game_world::changes::memory::hash(&self.held)
    }
}
