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
    let mut surfaces = HashMap::<Tile, u16>::new();
    let mut entrances = Vec::new();
    for b in buildings
        .into_iter()
        .filter(|b| b.construction == ConstructionState::Complete)
    {
        if b.kind == BuildingKind::Road {
            let surface = match b.age {
                aoe_protocol::Age::Dark => 1,
                aoe_protocol::Age::Feudal => 2,
                _ => 0,
            };
            surfaces.insert((b.footprint.min.x, b.footprint.min.y), surface);
        } else if b.kind.is_gate()
            || matches!(b.kind, BuildingKind::TownCenter | BuildingKind::Bridge)
        {
            entrances.push(b);
        }
    }
    if surfaces.is_empty() {
        return;
    }
    // A bridge bank is a visual endpoint only. Use the same corner and
    // shoulder rule as a road, including for a diagonal approach.
    let mut banks = Vec::new();
    for span in entrances.iter().filter_map(|b| b.bridge_span) {
        for p in [span.from, span.to] {
            for (dx, dy) in [
                (-1, 0),
                (1, 0),
                (0, -1),
                (0, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
                (1, 1),
            ] {
                if let Some(&style) = surfaces.get(&(p.x + dx, p.y + dy)) {
                    banks.push(((p.x, p.y), style));
                    break;
                }
            }
        }
    }
    surfaces.extend(banks);
    let roads = surfaces.keys().copied().collect();
    let mut marks = joins(&roads);
    // Stop at the threshold. Only extend a real road that faces the building.
    for b in entrances {
        let r = b.footprint;
        let mut connect = |(x, y): Tile, bit: u16| {
            if roads.contains(&(x, y)) {
                *marks.entry((x, y)).or_default() |= bit;
            }
        };
        if b.bridge_span.is_none() {
            for x in r.min.x..r.max.x {
                connect((x, r.min.y - 1), 8);
                connect((x, r.max.y), 16);
            }
            for y in r.min.y..r.max.y {
                connect((r.min.x - 1, y), 2);
                connect((r.max.x, y), 4);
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
        // A shoulder is between the same two road surfaces. Choose
        // the western end of its diagonal deterministically at a border.
        let surface = surfaces
            .get(&(x, y))
            .or_else(|| {
                if links & (64 | 256) != 0 {
                    surfaces.get(&(x - 1, y))
                } else if links & 32 != 0 {
                    surfaces.get(&(x, y + 1))
                } else {
                    surfaces.get(&(x, y - 1))
                }
            })
            .copied()
            .unwrap_or_default();
        appearance.road = links | (surface << 9);
    }
}

#[path = "roads/tests.rs"]
#[cfg(test)]
mod tests;
