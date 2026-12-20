use super::*;
use crate::{MapChunkGenerator, WaterKind};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn province_generation_partitions_the_same_land_deterministically_at_any_worker_count() {
    let terrain = MapChunkGenerator::new([47; 32], 11, 1025);
    let serial = ProvinceAtlas::generate(&terrain, 1, &|| false).unwrap();
    let parallel = ProvinceAtlas::generate(&terrain, 4, &|| false).unwrap();
    assert_eq!(serial, parallel);

    let side = terrain.width_tiles();
    let mut assigned = BTreeMap::new();
    let mut ordinary = 0;
    let mut sizes = BTreeMap::new();
    for province in &serial.provinces {
        let tiles: BTreeSet<_> = province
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
        let x_min = tiles.first().unwrap().x;
        let x_max = tiles.last().unwrap().x;
        let y_min = tiles.iter().map(|tile| tile.y).min().unwrap();
        let y_max = tiles.iter().map(|tile| tile.y).max().unwrap();
        assert!(x_max - x_min < MAX_SPAN && y_max - y_min < MAX_SPAN);
        sizes.insert(province.id, (province.area, x_min, x_max, y_min, y_max));
        if province.area >= MIN_AREA {
            ordinary += 1;
        }
        let mut visited = BTreeSet::from([province.centre]);
        let mut frontier = vec![province.centre];
        while let Some(tile) = frontier.pop() {
            for next in neighbors(tile) {
                if tiles.contains(&next) && visited.insert(next) {
                    frontier.push(next);
                }
            }
        }
        assert_eq!(visited, tiles, "disconnected province {}", province.id);
        for tile in tiles {
            assert!(assigned.insert(tile, province.id).is_none());
        }
    }
    assert!(
        ordinary >= 4,
        "large land masses should have province-sized divisions"
    );
    let mut checked = BTreeSet::new();
    for (&at, &id) in &assigned {
        let (area, x0, x1, y0, y1) = sizes[&id];
        if area >= MIN_AREA {
            continue;
        }
        for other in neighbors(at).iter().filter_map(|tile| assigned.get(tile)) {
            if id == *other || !checked.insert((id, *other)) {
                continue;
            }
            let (area_other, ox0, ox1, oy0, oy1) = sizes[other];
            assert!(
                area + area_other > MAX_AREA
                    || x1.max(ox1) - x0.min(ox0) >= MAX_SPAN
                    || y1.max(oy1) - y0.min(oy0) >= MAX_SPAN,
                "undersized province {id} could merge with adjoining province {other}",
            );
        }
    }
    for y in 0..side {
        for x in 0..side {
            let at = TileCoord::new(x, y);
            assert_eq!(
                assigned.contains_key(&at),
                terrain.water_at_with_cancel(at, &|| false).unwrap() == Some(WaterKind::None),
                "land coverage at {at:?}"
            );
        }
    }
}

#[test]
fn province_files_are_bound_to_map_identity_and_round_trip() {
    let terrain = MapChunkGenerator::new([17; 32], 1, 96);
    let atlas = ProvinceAtlas::generate(&terrain, 1, &|| false).unwrap();
    let hash = [19; 32];
    let bytes = atlas.encode(hash).unwrap();
    assert_eq!(ProvinceAtlas::decode(&bytes, hash, 96).unwrap(), atlas);
    ProvinceAtlas::verify(bytes.as_slice(), hash).unwrap();
    let served: ProvinceView =
        serde_json::from_slice(&ProvinceAtlas::read_view(bytes.as_slice(), hash).unwrap()).unwrap();
    assert_eq!(served, atlas.view());
    assert!(ProvinceAtlas::decode(&bytes, [20; 32], 96).is_err());
    let mut corrupt = bytes;
    *corrupt.last_mut().unwrap() ^= 1;
    assert!(ProvinceAtlas::decode(&corrupt, hash, 96).is_err());
    assert!(ProvinceAtlas::verify(corrupt.as_slice(), hash).is_err());
    let view = atlas.view();
    assert!(!view.borders.is_empty());
    assert!(!view.labels.is_empty());
}

#[test]
fn the_view_names_the_province_of_every_sample_cell() {
    let terrain = MapChunkGenerator::new([17; 32], 1, 96);
    let atlas = ProvinceAtlas::generate(&terrain, 1, &|| false).unwrap();
    let view = atlas.view();
    let total: u64 = view.cells.iter().map(|run| run[1]).sum();
    assert_eq!(total, u64::from(view.samples).pow(2));
    assert!(view.cells.windows(2).all(|pair| pair[0][0] != pair[1][0]));
    let known: BTreeSet<_> = atlas.provinces.iter().map(|p| p.id).collect();
    assert!(
        view.cells
            .iter()
            .all(|run| run[0] == 0 || known.contains(&run[0]))
    );
    assert!(view.cells.iter().any(|run| run[0] != 0));
}

#[test]
fn province_generation_cancels_without_returning_a_partial_atlas() {
    let terrain = MapChunkGenerator::new([17; 32], 1, 96);
    assert_eq!(
        ProvinceAtlas::generate(&terrain, 1, &|| true).unwrap_err(),
        EnvironmentPageError::Cancelled
    );
}

#[test]
fn province_census_uses_the_same_terrain_and_resource_amounts_as_play() {
    let terrain = MapChunkGenerator::new([67; 32], 14, 97);
    let atlas = ProvinceAtlas::generate(&terrain, 4, &|| false).unwrap();
    let ownership: BTreeMap<_, _> = atlas
        .provinces
        .iter()
        .flat_map(|province| {
            province
                .runs
                .iter()
                .flat_map(|run| run.tiles(atlas.side))
                .map(|at| (at, province.id))
        })
        .collect();
    let mut terrain_mix = BTreeMap::<u64, [u32; MATERIALS]>::new();
    let mut resources = BTreeMap::<u64, [u64; 4]>::new();
    for y in 0..4 {
        for x in 0..4 {
            let chunk = terrain
                .landscape_chunk_with_cancel(x, y, &|| false)
                .unwrap();
            for tile in chunk.tiles {
                if let Some(id) = ownership.get(&tile.tile) {
                    terrain_mix.entry(*id).or_default()[tile.terrain.material.base() as usize] += 1;
                }
            }
            for resource in chunk.resources {
                let node = resource.node;
                if let Some(id) = ownership.get(&node.tile) {
                    resources.entry(*id).or_default()[node.kind as usize] +=
                        u64::from(node.initial_amount);
                }
            }
        }
    }
    for province in &atlas.provinces {
        assert_eq!(province.terrain, terrain_mix[&province.id]);
        assert_eq!(
            province.resources,
            resources.get(&province.id).copied().unwrap_or_default()
        );
        for neighbor in &province.neighbors {
            let other = atlas
                .provinces
                .iter()
                .find(|other| other.id == neighbor.id)
                .unwrap();
            let reciprocal = other
                .neighbors
                .iter()
                .find(|back| back.id == province.id)
                .unwrap();
            assert_eq!(
                neighbor.crossing,
                reciprocal.crossing.map(|edge| ProvinceCrossing {
                    from: edge.to,
                    to: edge.from,
                    ..edge
                })
            );
        }
    }
}

#[test]
fn provinces_grow_across_windows_toward_the_area_target() {
    let terrain = MapChunkGenerator::new([47; 32], 11, 1536);
    let atlas = ProvinceAtlas::generate(&terrain, 4, &|| false).unwrap();
    let mut areas: Vec<_> = atlas.provinces.iter().map(|p| p.area).collect();
    areas.sort_unstable();
    assert!(areas[areas.len() / 2] >= 100_000, "{areas:?}");
    assert!(areas.last().unwrap() <= &300_000);
    assert!(atlas.provinces.iter().any(|p| {
        let windows: BTreeSet<_> = p
            .runs
            .iter()
            .map(|run| {
                let at = run.tiles(atlas.side).next().unwrap();
                (at.x / 512, at.y / 512)
            })
            .collect();
        windows.len() >= 3
    }));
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
