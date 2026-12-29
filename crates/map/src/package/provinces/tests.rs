use super::*;
use crate::{MapChunkGenerator, WaterKind};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn province_generation_partitions_the_same_land_deterministically_at_any_worker_count() {
    let terrain = MapChunkGenerator::new([47; 32], 11, 1025);
    let serial = ProvinceAtlas::generate(&terrain, 1, &|| false).unwrap();
    let parallel = ProvinceAtlas::generate(&terrain, 6, &|| false).unwrap();
    assert_eq!(serial, parallel);

    let side = terrain.width_tiles();
    // Index the complete grid once. Province ids start at one.
    let index = |at: TileCoord| (at.y * side + at.x) as usize;
    let adjacent = |at| {
        neighbors(at)
            .into_iter()
            .filter(move |p| (0..side).contains(&p.x) && (0..side).contains(&p.y))
    };
    let mut assigned = vec![0; (side * side) as usize];
    let mut visited = vec![false; assigned.len()];
    let mut ordinary = 0;
    let mut sizes = BTreeMap::new();
    for province in &serial.provinces {
        let tiles: Vec<_> = province
            .runs
            .iter()
            .flat_map(|run| run.tiles(side))
            .collect();
        assert_eq!(tiles.len(), province.area as usize);
        assert_eq!(
            tiles.iter().map(|&at| tile_order(side, at)).min(),
            Some(province.id)
        );
        assert!(tiles.contains(&province.centre));
        assert!(tiles.contains(&province.seat));
        assert_eq!(province.terrain.iter().sum::<u32>(), province.area);
        assert!(province.area <= 300_000);
        let x_min = tiles.iter().map(|t| t.x).min().unwrap();
        let x_max = tiles.iter().map(|t| t.x).max().unwrap();
        let y_min = tiles.iter().map(|tile| tile.y).min().unwrap();
        let y_max = tiles.iter().map(|tile| tile.y).max().unwrap();
        assert!(x_max - x_min < MAX_SPAN && y_max - y_min < MAX_SPAN);
        sizes.insert(province.id, (province.area, x_min, x_max, y_min, y_max));
        if province.area >= MIN_AREA {
            ordinary += 1;
        }
        for &at in &tiles {
            assert!((0..side).contains(&at.x) && (0..side).contains(&at.y));
            assert_eq!(assigned[index(at)], 0, "overlap at {at:?}");
            assigned[index(at)] = province.id;
        }
        let mut reached = 0;
        visited[index(province.centre)] = true;
        let mut frontier = vec![province.centre];
        while let Some(tile) = frontier.pop() {
            reached += 1;
            for next in adjacent(tile) {
                if assigned[index(next)] == province.id && !visited[index(next)] {
                    visited[index(next)] = true;
                    frontier.push(next);
                }
            }
        }
        assert_eq!(
            reached,
            tiles.len(),
            "disconnected province {}",
            province.id
        );
    }
    assert!(
        ordinary >= 4,
        "large land masses should have province-sized divisions"
    );
    let mut checked = BTreeSet::new();
    for y in 0..side {
        for x in 0..side {
            let at = TileCoord::new(x, y);
            let id = assigned[index(at)];
            assert_eq!(
                id != 0,
                terrain.water_at_with_cancel(at, &|| false).unwrap() == Some(WaterKind::None),
                "land coverage at {at:?}"
            );
            if id == 0 {
                continue;
            }
            let (area, x0, x1, y0, y1) = sizes[&id];
            if area >= MIN_AREA {
                continue;
            }
            for other in adjacent(at).map(|p| assigned[index(p)]) {
                if other == 0 || id == other || !checked.insert((id, other)) {
                    continue;
                }
                let (area_other, ox0, ox1, oy0, oy1) = sizes[&other];
                assert!(
                    area + area_other > MAX_AREA
                        || x1.max(ox1) - x0.min(ox0) >= MAX_SPAN
                        || y1.max(oy1) - y0.min(oy0) >= MAX_SPAN,
                    "undersized province {id} could merge with adjoining province {other}",
                );
            }
        }
    }
}

#[test]
fn map_cut_reindexes_retained_crossings_and_discards_outside_banks() {
    let terrain = MapChunkGenerator::new([47; 32], 11, 96);
    let rect = aoe_core::TileRect::from_xywh(29, 17, 14, 40);
    let local = terrain.cut(rect).unwrap();
    let bank = |x, y| TileCoord::new(x, y);
    let province = |x, y, other| {
        let p = bank(x, y);
        Province {
            id: tile_order(96, p),
            area: 1,
            centre: p,
            seat: p,
            harbour: None,
            terrain: [0; MATERIALS],
            resources: [0; 4],
            runs: vec![ChunkRun {
                chunk: (x / 32) as u32,
                start: (y * 32 + x % 32) as u16,
                len: 1,
            }],
            neighbors: vec![ProvinceNeighbor {
                id: tile_order(96, other),
                crossing: Some(ProvinceCrossing {
                    from: p,
                    to: other,
                    kind: CrossingKind::Ford,
                    walking_seconds: 12,
                }),
            }],
        }
    };
    let atlas = ProvinceAtlas {
        side: 96,
        provinces: vec![
            province(31, 18, bank(33, 18)),
            province(33, 18, bank(31, 18)),
            province(28, 19, bank(30, 19)),
            province(30, 19, bank(28, 19)),
        ],
    };
    let clipped = atlas.clip(rect, &local, &|| false).unwrap();
    assert_eq!(clipped.side, 40);
    assert_eq!(clipped.provinces.len(), 3);
    clipped.encode([1; 32]).unwrap();
    let left = &clipped.provinces[0];
    assert_eq!(left.id, 43);
    assert_eq!(left.runs[0].tiles(40).next(), Some(bank(2, 1)));
    assert_eq!(left.neighbors[0].id, 45);
    let ford = left.neighbors[0].crossing.unwrap();
    assert_eq!((ford.from, ford.to), (bank(2, 1), bank(4, 1)));
    assert!(clipped.provinces[2].neighbors.is_empty());
}
