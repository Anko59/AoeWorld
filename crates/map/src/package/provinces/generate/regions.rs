use super::*;
use drainage::{Extent, Partition};
use std::cmp::Reverse;

struct Census {
    area: u32,
    sum: [i64; 2],
    terrain: [u32; MATERIALS],
    resources: [u64; 4],
    runs: Vec<ChunkRun>,
    centre: (i64, u64, TileCoord),
    seat: (bool, Reverse<u16>, u16, i64, u64, TileCoord),
    harbour: Option<(bool, u16, i64, u64, TileCoord)>,
}

pub(super) fn collect(
    window: &Window,
    partition: &Partition,
    generator: &MapChunkGenerator,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<Province>, EnvironmentPageError> {
    let mut census = BTreeMap::new();
    for (index, &id) in partition.ids.iter().enumerate().filter(|(_, id)| **id != 0) {
        let tile = window.tile(index);
        let summary = census.entry(id).or_insert_with(|| Census {
            area: 0,
            sum: [0; 2],
            terrain: [0; MATERIALS],
            resources: [0; 4],
            runs: Vec::new(),
            centre: (i64::MAX, u64::MAX, tile),
            seat: (true, Reverse(0), u16::MAX, i64::MAX, u64::MAX, tile),
            harbour: None,
        });
        let surface = window.surfaces[index];
        summary.area += 1;
        summary.sum[0] += i64::from(tile.x);
        summary.sum[1] += i64::from(tile.y);
        summary.terrain[surface.material.base() as usize] += 1;
        if let Some((kind, amount)) = surface.resource {
            summary.resources[kind as usize] += u64::from(amount);
        }
    }
    let width = (window.side + CHUNK_TILES - 1) / CHUNK_TILES;
    for cy in (0..window.height).step_by(CHUNK_TILES as usize) {
        for cx in (0..window.width).step_by(CHUNK_TILES as usize) {
            let chunk = ((window.origin.y + cy) / CHUNK_TILES * width
                + (window.origin.x + cx) / CHUNK_TILES) as u32;
            for local in 0..CHUNK_AREA {
                let x = cx + local % CHUNK_TILES;
                let y = cy + local / CHUNK_TILES;
                if x >= window.width || y >= window.height {
                    continue;
                }
                let index = (y * window.width + x) as usize;
                let id = partition.ids[index];
                let Some(summary) = census.get_mut(&id) else {
                    continue;
                };
                record(
                    window,
                    index,
                    summary,
                    chunk,
                    local as u16,
                    generator,
                    cancelled,
                )?;
            }
        }
    }
    Ok(census
        .into_iter()
        .map(|(id, census)| Province {
            id,
            area: census.area,
            centre: census.centre.2,
            seat: census.seat.5,
            harbour: census.harbour.map(|key| key.4),
            terrain: census.terrain,
            resources: census.resources,
            runs: census.runs,
            neighbors: Vec::new(),
        })
        .collect())
}

fn record(
    window: &Window,
    index: usize,
    summary: &mut Census,
    chunk: u32,
    local: u16,
    generator: &MapChunkGenerator,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), EnvironmentPageError> {
    if let Some(run) = summary.runs.last_mut()
        && run.chunk == chunk
        && run.start + run.len == local
    {
        run.len += 1;
    } else {
        summary.runs.push(ChunkRun {
            chunk,
            start: local,
            len: 1,
        });
    }
    let tile = window.tile(index);
    let order = tile_order(window.side, tile);
    let dx = i64::from(tile.x) - summary.sum[0] / i64::from(summary.area);
    let dy = i64::from(tile.y) - summary.sum[1] / i64::from(summary.area);
    let distance = dx * dx + dy * dy;
    summary.centre = summary.centre.min((distance, order, tile));
    let surface = window.surfaces[index];
    let population = if surface.passable {
        generator
            .land_use_observation_at(tile, cancelled)?
            .map_or(0, |source| source.population_pressure)
    } else {
        0
    };
    summary.seat = summary.seat.min((
        !surface.passable,
        Reverse(population),
        surface.relief,
        distance,
        order,
        tile,
    ));
    if window.coastal(tile) && surface.passable {
        let key = (false, surface.relief, distance, order, tile);
        summary.harbour = Some(summary.harbour.map_or(key, |previous| previous.min(key)));
    }
    Ok(())
}

pub(super) fn merge_regions(
    side: i32,
    mut provinces: BTreeMap<u64, Province>,
    contacts: Contacts,
) -> Result<(Vec<Province>, Contacts), EnvironmentPageError> {
    // This pass can also join fragments separated by a window seam. A water
    // crossing links the regions but never makes their tile sets contiguous.
    let mut aliases = BTreeMap::new();
    let mut extents: BTreeMap<_, _> = provinces
        .iter()
        .map(|(&id, province)| (id, extent(province, side)))
        .collect();
    let mut candidates: Vec<_> = contacts
        .iter()
        .filter(|(_, contact)| contact.direct)
        .collect();
    // Prefer low passes within the coastal band or inland, with seams
    // winning ties. First pack toward the target, then absorb fragments
    // that would otherwise be stranded by that soft limit.
    candidates.sort_unstable_by_key(|&(&(a, b), contact)| {
        (
            provinces[&a].harbour.is_some() != provinces[&b].harbour.is_some(),
            contact.height,
            !contact.seam,
            a,
            b,
        )
    });
    for limit in [TARGET_AREA, MAX_AREA] {
        for &(&(a, b), contact) in &candidates {
            let (a, a_steps) = root(&aliases, a);
            let (b, b_steps) = root(&aliases, b);
            if a == b {
                continue;
            }
            // Keep the seat of the larger piece and canonically sort by tile ID
            // after the merge. The joining path may be absent on a cliff boundary.
            let (a, b) = if (provinces[&a].area, Reverse(a)) >= (provinces[&b].area, Reverse(b)) {
                (a, b)
            } else {
                (b, a)
            };
            let (left, right) = (&provinces[&a], &provinces[&b]);
            let area = left.area + right.area;
            let bounds = extents[&a].join(extents[&b]);
            if left.area.min(right.area) >= MIN_AREA || area > limit || !bounds.fits() {
                continue;
            }
            let mut right = provinces.remove(&b).ok_or(EnvironmentPageError::Invalid)?;
            let left = provinces.get_mut(&a).ok_or(EnvironmentPageError::Invalid)?;
            left.id = left.id.min(right.id);
            left.area = area;
            left.harbour = left.harbour.or(right.harbour);
            for (total, added) in left.terrain.iter_mut().zip(right.terrain) {
                *total += added;
            }
            for (total, added) in left.resources.iter_mut().zip(right.resources) {
                *total += added;
            }
            left.runs.append(&mut right.runs);
            extents.insert(a, bounds);
            let steps = contact
                .route
                .and_then(|route| {
                    route
                        .land_steps()?
                        .checked_add(a_steps)?
                        .checked_add(b_steps)
                })
                .unwrap_or(paths::UNREACHABLE);
            aliases.insert(b, (a, steps));
        }
    }
    let mut merged = Contacts::new();
    for ((a, b), mut contact) in contacts {
        let (a, a_steps) = root(&aliases, a);
        let (b, b_steps) = root(&aliases, b);
        if a != b {
            crossings::redirect(&mut contact, a_steps, b_steps);
            crossings::record(&mut merged, provinces[&a].id, provinces[&b].id, contact);
        }
    }
    let mut provinces: Vec<_> = provinces.into_values().collect();
    for province in &mut provinces {
        province
            .runs
            .sort_unstable_by_key(|run| (run.chunk, run.start));
    }
    provinces.sort_unstable_by_key(|province| province.id);
    Ok((provinces, merged))
}

fn root(aliases: &BTreeMap<u64, (u64, u32)>, mut id: u64) -> (u64, u32) {
    let mut steps: u32 = 0;
    while let Some(&(next, added)) = aliases.get(&id) {
        id = next;
        steps = steps.saturating_add(added);
    }
    (id, steps)
}

fn extent(province: &Province, side: i32) -> Extent {
    province
        .runs
        .iter()
        .fold(Extent::new(province.centre), |bounds, run| {
            let mut tiles = run.tiles(side);
            let Some(first) = tiles.next() else {
                return bounds;
            };
            let last = tiles.next_back().unwrap_or(first);
            if first.y == last.y {
                bounds.join(Extent::new(first)).join(Extent::new(last))
            } else {
                let start = first.x - i32::from(run.start) % CHUNK_TILES;
                bounds
                    .join(Extent::new(TileCoord::new(start, first.y)))
                    .join(Extent::new(TileCoord::new(start + CHUNK_TILES - 1, last.y)))
            }
        })
}
