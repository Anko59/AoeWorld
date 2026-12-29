use super::*;
use aoe_map::{CompactChunk, MapChunkGenerator, SurfaceKind, WaterKind};
use std::sync::Arc;

const CHUNKS: i32 = 6;
const SIDE: i32 = CHUNKS * 32;

/// A `SIDE` x `SIDE` map: `ground(x, y)` says (passable, water) and
/// `explored(x, y)` whether the fog knows the tile.
pub(super) fn map(
    ground: impl Fn(i32, i32) -> (bool, bool),
    explored: impl Fn(i32, i32) -> bool,
) -> World {
    let mut world = started();
    world.map_hash = Some([0; 32]);
    let generator = MapChunkGenerator::new([0; 32], 0, 200);
    for cy in 0..CHUNKS {
        for cx in 0..CHUNKS {
            let mut chunk = generator
                .landscape_chunk_with_cancel(cx, cy, &|| false)
                .unwrap();
            chunk.resources.clear();
            chunk.decorations.clear();
            for sample in &mut chunk.tiles {
                let (passable, water) = ground(sample.tile.x, sample.tile.y);
                sample.terrain.passable = passable;
                sample.terrain.game_height_level = 0;
                sample.terrain.surface.corner_game_height_levels = [0; 4];
                sample.terrain.surface.kind = SurfaceKind::Plateau;
                sample.terrain.water = if water {
                    WaterKind::Lake
                } else {
                    WaterKind::None
                };
            }
            Arc::make_mut(&mut world.catalog)
                .insert(&CompactChunk::encode(&chunk).unwrap())
                .unwrap();
        }
    }
    world.apply(M::FogState(FogState {
        revision: 1,
        tick: Tick(1),
        region: TileRect::from_xywh(0, 0, SIDE, SIDE),
        disabled: false,
        tiles: (0..SIDE * SIDE)
            .map(|i| u8::from(explored(i % SIDE, i / SIDE)) * 2)
            .collect(),
        overview: Vec::new(),
    }));
    world
}

fn overlaps(a: TileRect, b: TileRect) -> bool {
    a.min.x < b.max.x && a.max.x > b.min.x && a.min.y < b.max.y && a.max.y > b.min.y
}

/// Every tile the villager at `from` may walk to: not known to be blocked and
/// under no building. A flood of its own, apart from the search under test.
fn walk(
    world: &World,
    from: TileCoord,
    ground: impl Fn(i32, i32) -> (bool, bool),
) -> std::collections::BTreeSet<(i32, i32)> {
    let mut seen = std::collections::BTreeSet::from([(from.x, from.y)]);
    let mut edge = vec![(from.x, from.y)];
    while let Some((x, y)) = edge.pop() {
        for (x, y) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
            let tile = TileCoord::new(x, y);
            let open = (0..SIDE).contains(&x)
                && (0..SIDE).contains(&y)
                && !(world.fog.explored_exactly(tile) && !ground(x, y).0)
                && !world.buildings.values().any(|b| b.footprint.contains(tile));
            if open && seen.insert((x, y)) {
                edge.push((x, y));
            }
        }
    }
    seen
}

/// The search as it was, offering only sites with a side on `walked`: every
/// tile of every candidate asked of the maps.
fn tile_by_tile(
    world: &World,
    kind: BuildingKind,
    near: TileCoord,
    radius: i32,
    gap: i32,
    avoid: &[TileCoord],
    walked: &std::collections::BTreeSet<(i32, i32)>,
) -> Option<TileCoord> {
    let (side, depth) = (kind.side(), kind.depth());
    for r in 0..=radius {
        for dy in -r..=r {
            for dx in -r..=r {
                let origin = TileCoord::new(near.x + dx, near.y + dy);
                if dx.abs().max(dy.abs()) != r || avoid.contains(&origin) {
                    continue;
                }
                let rect = TileRect::from_xywh(origin.x, origin.y, side, depth);
                if rect.min.x < 2
                    || rect.min.y < 2
                    || rect.max.x > world.width - 2
                    || rect.max.y > world.height - 2
                {
                    continue;
                }
                let (mut dry, mut wet, mut ok) = (false, false, true);
                for y in rect.min.y..rect.max.y {
                    for x in rect.min.x..rect.max.x {
                        let tile = TileCoord::new(x, y);
                        if !world.fog.explored_exactly(tile) {
                            ok = false;
                        } else if kind == BuildingKind::Dock {
                            match world.catalog.dock_terrain(tile) {
                                Some((land, water)) if land || water => {
                                    dry |= land;
                                    wet |= water;
                                }
                                _ => ok = false,
                            }
                        } else if world.catalog.passable(tile) != Some(true) {
                            ok = false;
                        }
                    }
                }
                // A dock may touch a house; other buildings leave a street.
                let gap = gap.max(i32::from(kind != BuildingKind::Dock));
                let grown = TileRect::new(
                    TileCoord::new(rect.min.x - gap, rect.min.y - gap),
                    TileCoord::new(rect.max.x + gap, rect.max.y + gap),
                );
                let reached = (rect.min.x..rect.max.x)
                    .flat_map(|x| [(x, rect.min.y - 1), (x, rect.max.y)])
                    .chain(
                        (rect.min.y..rect.max.y)
                            .flat_map(|y| [(rect.min.x - 1, y), (rect.max.x, y)]),
                    )
                    .any(|tile| walked.contains(&tile));
                if ok
                    && reached
                    && (kind != BuildingKind::Dock || (dry && wet))
                    && !world
                        .buildings
                        .values()
                        .any(|b| overlaps(b.footprint, grown))
                {
                    return Some(origin);
                }
            }
        }
    }
    None
}

#[test]
fn the_chunk_resolved_search_picks_the_site_the_tile_by_tile_search_picked() {
    // A lake, a rocky strip, a fogged band, and a few buildings across chunk edges.
    let ground = |x: i32, y: i32| {
        let lake = (x - 60).pow(2) + (y - 90).pow(2) < 14 * 14;
        let rock = (x / 3 + y / 5) % 7 == 0 && x > 100;
        (!lake && !rock, lake)
    };
    let explored = |x: i32, y: i32| !((70..77).contains(&x) || ((120..131).contains(&y) && x < 90));
    let mut world = map(ground, explored);
    for (id, (x, y, w)) in [(31, (62, 70, 4)), (32, (96, 100, 3)), (33, (64, 31, 3))] {
        let mut b = building(id, ME, ConstructionState::Complete);
        b.footprint = TileRect::from_xywh(x, y, w, w);
        world.buildings.insert(EntityId(id), b);
    }
    let villager = world.units.values().find(|u| u.kind == UnitKind::Villager);
    let walked = walk(&world, villager.unwrap().position.tile_floor(), ground);
    let mut found = 0;
    for kind in [
        BuildingKind::House,
        BuildingKind::Barracks,
        BuildingKind::TownCenter,
        BuildingKind::Dock,
    ] {
        for near in [(66, 80), (96, 96), (34, 34), (126, 126), (3, 3), (190, 190)] {
            for (radius, gap) in [(0, 0), (6, 1), (30, 2)] {
                let near = TileCoord::new(near.0, near.1);
                let refused = [near, TileCoord::new(near.x + 1, near.y)];
                for avoid in [&refused[..0], &refused[..]] {
                    let expected = tile_by_tile(&world, kind, near, radius, gap, avoid, &walked);
                    let site = world.find_build_site(kind, near, radius, gap, avoid);
                    assert_eq!(site, expected, "{kind:?} near {near:?} r{radius} gap{gap}");
                    found += usize::from(site.is_some());
                }
            }
        }
    }
    assert!(found > 20, "the layouts must exercise both outcomes");
}

#[test]
fn the_searches_of_one_turn_go_on_from_one_walk() {
    let mut world = map(|_, _| (true, false), |_, _| true);
    for id in 0..64 {
        let mut worker = unit(100 + id, ME, UnitKind::Villager);
        let tile = TileCoord::new(8 + 22 * (id as i32 % 8), 8 + 22 * (id as i32 / 8));
        worker.position = WorldPosition::from_tile_center(tile).unwrap();
        tick(&mut world, 1, |d| d.units.push(worker));
    }
    let search = |world: &World, x, y| {
        world.find_build_site(BuildingKind::House, TileCoord::new(x, y), 6, 1, &[])
    };
    assert!(search(&world, 40, 40).is_some());
    let (first, reuses) = world.walked();
    assert!(first > 0);
    assert_eq!(reuses, 0);
    for _ in 0..20 {
        assert!(search(&world, 40, 40).is_some());
    }
    assert_eq!(world.walked(), (first, 20), "no search started afresh");
    for x in (10..180).step_by(10) {
        assert!(search(&world, x, 180 - x).is_some());
    }
    let (walked, reuses) = world.walked();
    assert_eq!(reuses, 37);
    assert!(walked <= (SIDE * SIDE) as usize, "{walked} tiles walked");
}
