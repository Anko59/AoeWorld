//! Resolve overlaps between standing actors and nearby footprint-sorted sprites.
use super::*;
use bounds::{ROCK_HALF_EXTENT, bridge_deck, building_half_extent, footprint_depth};
use std::collections::{BTreeMap, HashMap};

/// Cell side, in tiles, of the lookup that keeps the scan off distant buildings.
const CELL: f64 = 8.0;
/// Allow sprite overlap around the footprint while keeping queries local.
const REACH: f64 = 3.0;
/// Half side, in tiles, of the box a corpse covers.
const CORPSE_REACH: f64 = 1.0;
const CORPSE_LEVEL_TOLERANCE: f32 = 0.5;
/// Tie-break above the building so the actor wins the equal-depth comparison.
const MARGIN: f64 = 0.01;

#[derive(Clone, Copy)]
struct Footprint {
    lower: [f64; 2],
    upper: [f64; 2],
    depth: f64,
    /// Corpses lift nearby actors standing on the same level.
    corpse_height: Option<f32>,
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
            if unit.kind.is_corpse() {
                let base =
                    crate::ground_contact::depth(unit.position, f64::from(unit.elevation_meters));
                fronts.insert(Footprint {
                    lower: unit.position.map(|v| v - CORPSE_REACH),
                    upper: unit.position.map(|v| v + CORPSE_REACH),
                    depth: base + super::bounds::CORPSE_CEILING,
                    corpse_height: Some(unit.elevation_meters),
                });
                continue;
            }
            let half = if unit.kind.imported_building() {
                let Some(half) = unit.visual.building_half_size() else {
                    continue;
                };
                half
            } else {
                if unit.kind.building_side().is_none()
                    || bridge_deck(*unit)
                    || unit.kind.building_id() == Some(50)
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
            corpse_height: None,
        });
    }

    fn insert(&mut self, entry: Footprint) {
        let reach = if entry.corpse_height.is_some() {
            0.0
        } else {
            REACH
        };
        let (x0, x1) = (cell(entry.lower[0] - reach), cell(entry.upper[0] + reach));
        let (y0, y1) = (cell(entry.lower[1] - reach), cell(entry.upper[1] + reach));
        for x in x0..=x1 {
            for y in y0..=y1 {
                self.cells.entry([x, y]).or_default().push(entry);
            }
        }
    }

    /// Choose actor order at the ground contact point. Both the near face
    /// and the projected width come from the footprint.
    pub(super) fn actor_depth(&self, position: [f64; 2], height: f32, depth: f64) -> f64 {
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
            if let Some(corpse_height) = b.corpse_height {
                if (height - corpse_height).abs() <= CORPSE_LEVEL_TOLERANCE
                    && (0..2).all(|axis| {
                        position[axis] >= b.lower[axis] && position[axis] <= b.upper[axis]
                    })
                {
                    floor = floor.max(b.depth + MARGIN);
                }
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
