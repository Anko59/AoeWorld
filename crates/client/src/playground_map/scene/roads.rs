//! Mark only the affected ground patch. The rasterizers measure distance to
//! these centre lines in tile coordinates, before the slope and camera projection.
use aoe_protocol::{BuildingKind, ConstructionState, GameplayBuildingState};
use aoe_rendering::{SceneTerrain, SceneTerrainAppearance};
use std::collections::{HashMap, HashSet};

type Tile = (i32, i32);

// Bit zero is a built centre. The next four bits face +x, -x, +y, -y.
// Bits 5..8 address quadrants, with x sign in bit 0 and y sign in bit 1.
fn corner(dx: i32, dy: i32) -> u16 {
    32 << (u16::from(dx < 0) + 2 * u16::from(dy < 0))
}

fn joins(roads: &HashSet<Tile>) -> HashMap<Tile, u16> {
    let mut marks = HashMap::with_capacity(roads.len());
    for &(x, y) in roads {
        let mut arms = 1;
        for (dx, dy, bit) in [(1, 0, 2), (-1, 0, 4), (0, 1, 8), (0, -1, 16)] {
            if roads.contains(&(x + dx, y + dy)) {
                arms |= bit;
            }
        }
        // Never cut across a right angle. Each diagonal passes through
        // four tiles at the common corner, including two unbuilt shoulders.
        for dy in [-1, 1] {
            if roads.contains(&(x + 1, y + dy))
                && !roads.contains(&(x + 1, y))
                && !roads.contains(&(x, y + dy))
            {
                arms |= corner(1, dy);
                *marks.entry((x + 1, y + dy)).or_default() |= corner(-1, -dy);
                *marks.entry((x + 1, y)).or_default() |= corner(-1, dy);
                *marks.entry((x, y + dy)).or_default() |= corner(1, -dy);
            }
        }
        *marks.entry((x, y)).or_default() |= arms;
    }
    marks
}

pub(super) fn paint<'a>(
    terrain: &mut [SceneTerrain],
    buildings: impl IntoIterator<Item = &'a GameplayBuildingState>,
) {
    let mut roads = HashSet::new();
    let mut banks = Vec::new();
    for b in buildings
        .into_iter()
        .filter(|b| b.construction == ConstructionState::Complete)
    {
        if b.kind == BuildingKind::Road {
            roads.insert((b.footprint.min.x, b.footprint.min.y));
        } else if let Some(span) = b.bridge_span {
            banks.extend([span.from, span.to]);
        }
    }
    if roads.is_empty() {
        return;
    }
    let mut marks = joins(&roads);
    for p in banks {
        for (x, y, bit) in [
            (p.x - 1, p.y, 2),
            (p.x + 1, p.y, 4),
            (p.x, p.y - 1, 8),
            (p.x, p.y + 1, 16),
        ] {
            if roads.contains(&(x, y)) {
                *marks.entry((x, y)).or_default() |= bit;
            }
        }
    }
    for tile in terrain {
        let [x, y] = tile.position.map(|p| p.floor() as i32);
        if tile.surface.water != 0 {
            continue;
        }
        let Some(&links) = marks.get(&(x, y)) else {
            continue;
        };
        let appearance = tile.appearance.get_or_insert(SceneTerrainAppearance {
            road: 0,
            canopy_strength: 0,
            floor_strength: 0,
            palette: 0,
            exposure: 0,
            height_band: 0,
        });
        appearance.road = links;
    }
}

#[path = "roads/tests.rs"]
#[cfg(test)]
mod tests;
