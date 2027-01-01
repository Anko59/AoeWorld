//! Adjacent sculpted corners share eight distant source samples. Peak,
//! ground cover and tree queries also revisit the same drawn corners.
//! Keep one bounded window per thread and height kind, tagged by map and
//! coordinates so eviction and query order cannot affect the terrain.
use super::*;
use std::cell::RefCell;

const SIDE: usize = 64;
type Window<T> = RefCell<Box<[Option<(u64, TileCoord, T)>]>>;
thread_local! {
    static SOURCE: Window<i32> = RefCell::new(vec![None; SIDE * SIDE].into_boxed_slice());
    static DRAWN: Window<i64> = RefCell::new(vec![None; SIDE * SIDE].into_boxed_slice());
}

fn read<T: Copy + 'static>(
    window: &'static std::thread::LocalKey<Window<T>>,
    map: &MapChunkGenerator,
    at: TileCoord,
    cancelled: &dyn Fn() -> bool,
    sample: impl FnOnce() -> Result<Option<T>, EnvironmentPageError>,
) -> Result<Option<T>, EnvironmentPageError> {
    if !map.sculpted || crate::terrain::point_memo::SLOTS == 0 {
        return sample();
    }
    if cancelled() {
        return Err(EnvironmentPageError::Cancelled);
    }
    let id = map.derived.id();
    let slot = (at.y as usize % SIDE) * SIDE + at.x as usize % SIDE;
    if let Some((owner, position, value)) = window.with(|cell| cell.borrow()[slot])
        && owner == id
        && position == at
    {
        return Ok(Some(value));
    }
    // A provider can itself query terrain. Never borrow across a read.
    let value = sample()?;
    if let Some(height) = value {
        window.with(|cell| cell.borrow_mut()[slot] = Some((id, at, height)));
    }
    Ok(value)
}

impl MapChunkGenerator {
    /// Drawn geographic height of a corner, before water flattens banks.
    pub fn shaped_height(
        &self,
        x: i32,
        y: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<i64>, EnvironmentPageError> {
        read(&DRAWN, self, TileCoord::new(x, y), cancelled, || {
            self.compute_height(x, y, cancelled)
        })
    }
    pub(super) fn corner_height(
        &self,
        x: i32,
        y: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<i32>, EnvironmentPageError> {
        read(&SOURCE, self, TileCoord::new(x, y), cancelled, || {
            self.source_height(x, y, cancelled)
        })
    }
}
