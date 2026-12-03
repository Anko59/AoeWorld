//! Windowed drainage graph with exact land components at its vertices.
//! Cuts use land area and span. Window seams bound scratch space independently
//! of map size, with adjacent seam regions considered again during the merge.
use super::*;
use std::collections::BTreeMap;

mod crossings;
mod drainage;
mod paths;
mod regions;
mod window;
use crossings::Contacts;
use window::{WINDOW, Window};

struct WindowResult {
    provinces: Vec<Province>,
    contacts: Contacts,
    boundary: [Vec<Option<crossings::Edge>>; 4],
}

pub(super) fn run(
    generator: &MapChunkGenerator,
    workers: usize,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<ProvinceAtlas, EnvironmentPageError> {
    let side = generator.width_tiles();
    if !(1..=crate::request::MAX_TILES_PER_SIDE as i32).contains(&side) {
        return Err(EnvironmentPageError::Invalid);
    }
    let columns = ((side + WINDOW - 1) / WINDOW) as usize;
    let workers = workers.clamp(1, columns);
    let mut contacts = Contacts::new();
    let mut provinces = BTreeMap::new();
    let mut previous: Vec<WindowResult> = Vec::new();
    for row in 0..columns {
        let work = |start| {
            let terrain = generator.navigation_preparation_worker();
            let mut results = Vec::new();
            for col in (start..columns).step_by(workers) {
                let origin = TileCoord::new(col as i32 * WINDOW, row as i32 * WINDOW);
                let window = Window::sample(&terrain, origin, cancelled)?;
                results.push((col, window.partition(&terrain, cancelled)?));
            }
            Ok::<_, EnvironmentPageError>(results)
        };
        let mut current = if workers == 1 {
            work(0)?
        } else {
            std::thread::scope(|scope| {
                let jobs: Vec<_> = (0..workers)
                    .map(|start| scope.spawn(move || work(start)))
                    .collect();
                let mut windows = Vec::new();
                for job in jobs {
                    windows.extend(
                        job.join()
                            .map_err(|_| EnvironmentPageError::Unavailable)??,
                    );
                }
                Ok::<_, EnvironmentPageError>(windows)
            })?
        };
        current.sort_unstable_by_key(|(index, _)| *index);
        let mut row = Vec::with_capacity(columns);
        for (index, mut window) in current {
            if let Some(left) = row.last() {
                crossings::seam(left, &window, false, &mut contacts);
            }
            if let Some(above) = previous.get(index) {
                crossings::seam(above, &window, true, &mut contacts);
            }
            for (pair, contact) in std::mem::take(&mut window.contacts) {
                crossings::insert(&mut contacts, pair, contact);
            }
            provinces.extend(
                window
                    .provinces
                    .drain(..)
                    .map(|province| (province.id, province)),
            );
            row.push(window);
        }
        previous = row;
    }
    if cancelled() {
        return Err(EnvironmentPageError::Cancelled);
    }
    let (mut provinces, contacts) = regions::merge_regions(side, provinces, contacts)?;
    crossings::connect(&mut provinces, contacts)?;
    Ok(ProvinceAtlas { side, provinces })
}

#[cfg(test)]
mod tests;
