//! Resolve overlaps between standing actors and nearby footprint-sorted sprites.
use super::*;
use bounds::{ROCK_HALF_EXTENT, bridge_deck, building_half_extent, footprint_depth};
use std::collections::{BTreeMap, HashMap};

/// Cell side, in tiles, of the lookup that keeps the scan off distant buildings.
const CELL: f64 = 8.0;
/// Allow sprite overlap around the footprint while keeping queries local.
const REACH: f64 = 3.0;
/// Tie-break above the building so the actor wins the equal-depth comparison.
const MARGIN: f64 = 0.01;

#[derive(Clone, Copy)]
struct Footprint {
    lower: [f64; 2],
    upper: [f64; 2],
    depth: f64,
}

#[derive(Default)]
pub(super) struct Fronts {
    cells: HashMap<[i32; 2], Vec<Footprint>>,
}

fn cell(value: f64) -> i32 {
    (value / CELL).floor() as i32
}

impl Fronts {
    pub(super) fn new(
        art: &GameArt,
        units: &[SceneUnit],
        resources: &[SceneResource],
        foundation_depths: &BTreeMap<aoe_core::EntityId, f64>,
    ) -> Self {
        let mut fronts = Self::default();
        for unit in units {
            if unit.visual.ghost() {
                continue;
            }
            // Rubble lies on the ground and never hides an actor.
            let half = if unit.kind.imported_building() {
                let Some(half) = unit.visual.building_half_size() else {
                    continue;
                };
                if unit.kind.imported_corpse() && !unit.visual.moving() {
                    continue;
                }
                half
            } else {
                if unit.kind.building_side().is_none()
                    || bridge_deck(*unit)
                    || unit.kind.building_id() == Some(50)
                    || super::village::lies_flat(art, *unit)
                {
                    continue;
                }
                let id = unit.kind.oriented_building_id(unit.facing);
                let art = art.compositions.iter().find(|b| Some(b.unit_id) == id);
                building_half_extent(*unit, art)
            };
            let depth = footprint_depth(unit.position, f64::from(unit.elevation_meters), half);
            let depth = foundation_depths
                .get(&unit.id)
                .map_or(depth, |&ground| depth.max(ground));
            fronts.insert_footprint(unit.position, half, depth);
        }
        for &rock in resources.iter().filter(|r| r.kind == SceneResource::ROCK) {
            if !environment::present(art, rock) && scenery::frame(art, rock).is_none() {
                continue;
            }
            fronts.insert_footprint(
                rock.position,
                ROCK_HALF_EXTENT,
                footprint_depth(rock.position, rock.elevation_meters, ROCK_HALF_EXTENT),
            );
        }
        fronts
    }

    fn insert_footprint(&mut self, center: [f64; 2], half: [f64; 2], depth: f64) {
        self.insert(Footprint {
            lower: [0, 1].map(|axis| center[axis] - half[axis]),
            upper: [0, 1].map(|axis| center[axis] + half[axis]),
            depth,
        });
    }

    fn insert(&mut self, entry: Footprint) {
        let (x0, x1) = (cell(entry.lower[0] - REACH), cell(entry.upper[0] + REACH));
        let (y0, y1) = (cell(entry.lower[1] - REACH), cell(entry.upper[1] + REACH));
        for x in x0..=x1 {
            for y in y0..=y1 {
                self.cells.entry([x, y]).or_default().push(entry);
            }
        }
    }

    /// Choose actor order at the ground contact point. Both the near face
    /// and the projected width come from the footprint.
    pub(super) fn actor_depth(&self, position: [f64; 2], depth: f64) -> f64 {
        let Some(list) = self.cells.get(&[cell(position[0]), cell(position[1])]) else {
            return depth;
        };
        let mut floor = f64::NEG_INFINITY;
        let mut ceiling = f64::INFINITY;
        let lateral = position[0] - position[1];
        for b in list {
            if (0..2).any(|axis| {
                position[axis] < b.lower[axis] - REACH || position[axis] > b.upper[axis] + REACH
            }) {
                continue;
            }
            // Classify feet against the footprint in the ground plane. Height
            // changes the two contacts' render depths, but cannot move a foot
            // across a footprint edge. Include art overhanging the near faces.
            let in_front = (position[0] >= b.upper[0] && position[1] >= b.lower[1])
                || (position[1] >= b.upper[1] && position[0] >= b.lower[0]);
            let within_width =
                (b.lower[0] - b.upper[1]..=b.upper[0] - b.lower[1]).contains(&lateral);
            if in_front {
                floor = floor.max(b.depth + MARGIN);
            } else if within_width {
                ceiling = ceiling.min(b.depth - MARGIN);
            }
        }
        depth.max(floor).min(ceiling)
    }
}
