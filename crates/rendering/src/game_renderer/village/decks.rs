//! Actors on a bridge stay in front of the flat deck pieces beneath them.
use super::*;

/// Depth of a deck piece above the ground at its tile centre: its art hangs
/// this far below its anchor, and ground further down the screen is drawn over
/// whatever a shallower piece has there. Timber stands on longer posts.
const STONE_CLEARANCE: f64 = 2.25;
const TIMBER_CLEARANCE: f64 = 3.25;
/// Orders two pieces at the same tile depth along their bridge.
const DECK_ORDER: f64 = 0.001;
/// Puts an actor just in front of the deck pieces around it.
const ACTOR_GAP: f64 = 0.01;

/// The depth of the deck piece at `position`. A piece on its bridge's centre
/// line stands at the middle of its tile along the bridge, and sorts by that
/// tile's centre: it covers its own tile's water and hides no actor there.
pub(super) fn depth(unit: SceneUnit) -> f64 {
    let position = unit.position;
    let elevation = f64::from(unit.elevation_meters);
    let clearance = if unit.facing & SceneUnit::WOODEN_DECK == 0 {
        STONE_CLEARANCE
    } else {
        TIMBER_CLEARANCE
    };
    let on_line = position.iter().any(|p| (p - p.floor() - 0.5).abs() < 1e-6);
    let centre = if on_line {
        position.map(|p| p.floor() + 0.5)
    } else {
        position
    };
    let past_centre = position[0] + position[1] - centre[0] - centre[1];
    crate::ground_contact::depth(centre, elevation) + clearance + DECK_ORDER * past_centre
}

/// The depth of the bridge piece on each tile of a scene, sorted by tile.
pub(super) struct Decks(Vec<([i32; 2], f64)>);

impl Decks {
    pub(super) fn new(units: &[SceneUnit]) -> Self {
        let mut pieces = units
            .iter()
            .filter(|u| {
                !u.visual.ghost()
                    && u.kind
                        .building_slot()
                        .is_some_and(|slot| (65..=70).contains(&slot))
            })
            .map(|u| (tile(u.position), depth(*u)))
            .collect::<Vec<_>>();
        aoe_core::sort_by_u64(&mut pieces, |(tile, _)| {
            aoe_core::tile_key(tile[0], tile[1])
        });
        pieces.dedup_by_key(|piece| piece.0);
        Self(pieces)
    }

    fn piece(&self, tile: [i32; 2]) -> Option<f64> {
        let key = aoe_core::tile_key(tile[0], tile[1]);
        self.0
            .binary_search_by_key(&key, |(t, _)| aoe_core::tile_key(t[0], t[1]))
            .ok()
            .map(|i| self.0[i].1)
    }

    /// The depth of an actor at `position` that would be drawn at `depth`. On a
    /// deck it stays in front of the pieces on the tiles around it: their art
    /// reaches over its tile.
    pub(super) fn raise(&self, position: [f64; 2], depth: f64) -> f64 {
        let at = tile(position);
        if self.piece(at).is_none() {
            return depth;
        }
        let front = (-1..=1)
            .flat_map(|x| (-1..=1).map(move |y| [at[0] + x, at[1] + y]))
            .filter_map(|near| self.piece(near))
            .fold(depth, f64::max);
        // Actors raised to one piece keep their order among themselves.
        let within = position[0] - f64::from(at[0]) + position[1] - f64::from(at[1]);
        front + ACTOR_GAP + DECK_ORDER * within
    }
}

fn tile(position: [f64; 2]) -> [i32; 2] {
    [position[0].floor() as i32, position[1].floor() as i32]
}
