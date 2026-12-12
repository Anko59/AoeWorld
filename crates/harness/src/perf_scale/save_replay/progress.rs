//! Finite-window movement observations, sampled outside the instruction span.
use aoe_simulation::GameWorld;
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Tile = (i32, i32);
struct Unit {
    tile: Tile,
    target: Tile,
    moved: bool,
    arrived: bool,
    active: bool,
    seen: u64,
    labor: bool,
    start: Tile,
    first: Tile,
}

#[derive(Default)]
pub(super) struct Progress(BTreeMap<u32, Unit>);

impl Progress {
    pub(super) fn sample(&mut self, world: &GameWorld) {
        for unit in world.units() {
            let tile = unit.position.tile_floor();
            let target = world.movement_order(unit.id).map(|order| {
                let tile = order.destination.tile_floor();
                (tile.x, tile.y)
            });
            if matches!(
                unit.kind,
                aoe_simulation::UnitKind::Villager | aoe_simulation::UnitKind::FishingShip
            ) {
                self.sample_unit(unit.id.0, (tile.x, tile.y), target, world.tick().0, true);
            } else {
                self.observe(unit.id.0, (tile.x, tile.y), target, world.tick().0);
            }
        }
    }

    pub(super) fn observe(&mut self, id: u32, tile: Tile, target: Option<Tile>, tick: u64) {
        self.sample_unit(id, tile, target, tick, false);
    }

    fn sample_unit(&mut self, id: u32, tile: Tile, target: Option<Tile>, tick: u64, labor: bool) {
        if let Some(unit) = self.0.get_mut(&id) {
            unit.moved |= unit.tile != tile;
            // Also observe completion when movement removed the order this tick.
            unit.arrived |= tile == unit.target || target == Some(tile);
            unit.tile = tile;
            if let Some(target) = target {
                unit.target = target;
            }
            unit.active = target.is_some();
            unit.seen = tick;
        } else if let Some(target) = target {
            self.0.insert(
                id,
                Unit {
                    tile,
                    target,
                    moved: false,
                    arrived: tile == target,
                    active: true,
                    seen: tick,
                    labor,
                    start: tile,
                    first: target,
                },
            );
        }
    }

    /// Distance from the first observed destination at the last observation.
    /// Later orders can take the same unit away from that tile again.
    fn band(&self, labor: bool, minimum: u32) -> Value {
        let dist = |a: Tile, b: Tile| a.0.abs_diff(b.0).max(a.1.abs_diff(b.1));
        let mut totals = [0u64; 6];
        for u in self
            .0
            .values()
            .filter(|u| u.labor == labor && dist(u.first, u.start) >= minimum)
        {
            totals[0] += 1;
            totals[1] += u64::from(u.arrived);
            totals[2] += u64::from(u.moved);
            totals[3] += u64::from(dist(u.start, u.tile));
            totals[4] += u64::from(dist(u.first, u.start));
            totals[5] += u64::from(dist(u.first, u.tile));
        }
        let [ordered, arrived, moved, displacement, initial, remaining] = totals;
        json!({"ordered":ordered,"arrived":arrived,"moved":moved,"displacement_tiles":displacement,
              "first_goal_distance":initial,"remaining_distance":remaining})
    }

    pub(super) fn summary(&self, final_tick: u64) -> Value {
        let count = |predicate: fn(&Unit) -> bool| self.0.values().filter(|u| predicate(u)).count();
        json!({
            "workers": self.band(true, 0),
            "others": self.band(false, 0),
            "distant_others": self.band(false, 24),
            "ordered_units": self.0.len(),
            "arrived_units": count(|u| u.arrived),
            "never_arrived_units": count(|u| !u.arrived),
            "zero_tile_movement_units": count(|u| !u.moved),
            "active_at_end_units": self.0.values().filter(|u| u.seen == final_tick && u.active).count(),
            "removed_units": self.0.values().filter(|u| u.seen != final_tick).count(),
            "limits": "Units observed with a movement order at tick boundaries, including the initial state. Arrival means reaching an observed destination tile at least once; motion means changing tile after first observation. Ongoing, replaced, failed and removed orders can be in never-arrived; these counts alone do not prove a unit is stuck. Sub-tile motion and orders issued and completed within one tick are not observed."
        })
    }
}
