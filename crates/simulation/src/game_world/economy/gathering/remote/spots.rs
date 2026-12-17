//! Work spots held by parked gatherers (#1370 B2b), by duty cycle. A walking
//! gatherer stands on its spot only while it works; the rest of each trip it
//! walks to the drop-off and back and the spot is free. A parked gatherer
//! holds its site's spot for the same share of the time: a spot takes parked
//! gatherers until their shares add up to the whole. Holding it whole
//! (#1520) left a busy site's later workers without a spot, idle.
use super::*;
use aoe_core::WorldPosition;
use std::collections::HashMap;

/// A spot's share in thousandths of the time.
const WHOLE: u32 = 1_000;

/// The share of each spot held by parked gatherers, kept by the job table's
/// writes (`Gatherers::insert` and `remove`).
#[derive(Debug, Default)]
pub(crate) struct ParkedSpots {
    held: HashMap<(i32, i32), u32>,
}

impl ParkedSpots {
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
    ) -> Option<(WorldPosition, u16)> {
        let unit = self.units[index].state;
        let dropoff = self.trip_dropoff(&unit, task)?;
        let parked = &self.economy.gatherers.parked;
        self.static_work_positions(unit.kind, task.tile)
            .inner
            .iter()
            .copied()
            .find_map(|at| {
                let (work, walk, _) =
                    self.trip_times(index, task, at.tile_floor(), dropoff.footprint)?;
                let share = (work * u64::from(WHOLE) / (work + walk).max(1))
                    .clamp(1, u64::from(WHOLE)) as u32;
                (parked.load(at) + share <= WHOLE
                    && !self.destination_point_reserved(at, unit.id)
                    && !self.position_occupied(index, at, true))
                .then_some((at, share as u16))
            })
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
}
