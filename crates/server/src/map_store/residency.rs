use super::{MAX_PAGE_BYTES, MapStoreError, height_range::HeightRange, read_bounded_file};
use aoe_map::{
    ENVIRONMENT_PAGE_SAMPLES, ElevationPage, EnvironmentPage, EnvironmentPageError,
    EnvironmentPageKey, EnvironmentPageProvider, FieldPyramid, HistoricalLandUsePage,
    HydrologyEvidencePage, MapPackage, ModernLandCoverPage, PageLayer, PageRootBuilder,
    PotentialBiomePage, WaterPage,
};
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

pub(crate) const MAX_RESIDENT_ENVIRONMENT_PAGES: usize = 128;
// 64 MiB admits the supported 16,384-sample pyramid with its four layered
// fields plus the separately bounded typed evidence grids.
const MAX_PAGE_INDEX_BYTES: usize = 64 * 1024 * 1024;
// The index stores one fixed-size key/hash/location record per page. The
// shared root path is accounted for once in PageResidency rather than once
// per entry; this budget also leaves room for BTree node overhead.
const PAGE_INDEX_ENTRY_BYTES: usize = 96;

#[derive(Clone, Debug)]
struct PageEntry {
    expected_hash: [u8; 32],
}

#[derive(Debug, Default)]
struct PageCache {
    pages: BTreeMap<EnvironmentPageKey, Arc<EnvironmentPage>>,
    order: VecDeque<EnvironmentPageKey>,
}

/// Native runtime adapter for one immutable package. Opening retains only
/// page paths, expected content hashes and the height bounds of the scanned
/// pages; decoded pages are bounded by a deterministic LRU and are
/// independently re-verified on every reload.
#[derive(Debug)]
pub(crate) struct PageResidency {
    root: PathBuf,
    entries: BTreeMap<EnvironmentPageKey, PageEntry>,
    cache: Mutex<PageCache>,
    height_bounds: Option<(i16, i16)>,
    hydrology: Option<(aoe_map::HydrologyEvidenceIndex, u64)>,
    verified_page_loads: AtomicU64,
}

impl PageResidency {
    pub(crate) fn open(
        directory: &Path,
        package: &MapPackage,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<Self>, MapStoreError> {
        if cancelled() {
            return Err(MapStoreError::Cancelled);
        }
        package
            .validate()
            .map_err(|error| invalid(directory, error))?;
        let hydrology = package
            .environment
            .hydrology_evidence
            .clone()
            .map(|index| (index, package.estimate.tiles_per_side));
        let mut entries = BTreeMap::new();
        let root = directory.join("pages").join(package.content_hash_hex());
        let mut heights = HeightRange::new();
        scan_layer(
            &root,
            PageLayer::Elevation,
            &package.environment.elevation,
            &mut entries,
            &mut heights,
            cancelled,
        )?;
        if let Some(field) = &package.environment.water {
            scan_layer(
                &root,
                PageLayer::Water,
                field,
                &mut entries,
                &mut heights,
                cancelled,
            )?;
        }
        if let Some(field) = &package.environment.vegetation {
            scan_layer(
                &root,
                PageLayer::Vegetation,
                field,
                &mut entries,
                &mut heights,
                cancelled,
            )?;
        }
        if let Some(field) = &package.environment.historical_land_use {
            scan_layer(
                &root,
                PageLayer::HistoricalLandUse,
                field,
                &mut entries,
                &mut heights,
                cancelled,
            )?;
        }
        if let Some(context) = &hydrology {
            scan_evidence_layer(
                &root,
                PageLayer::HydrologyEvidence,
                context,
                &mut entries,
                &mut heights,
                cancelled,
            )?;
            scan_evidence_layer(
                &root,
                PageLayer::ModernLandCover,
                context,
                &mut entries,
                &mut heights,
                cancelled,
            )?;
        }
        Ok(Arc::new(Self {
            root,
            entries,
            cache: Mutex::new(PageCache::default()),
            height_bounds: heights.levels(package.request.compression),
            hydrology,
            verified_page_loads: AtomicU64::new(0),
        }))
    }

    /// Lowest and highest game height level of the pages read by `open`;
    /// `None` only for a package without prepared pages.
    pub(crate) fn height_bounds(&self) -> Option<(i16, i16)> {
        self.height_bounds
    }

    pub(crate) fn storage_bytes(&self) -> usize {
        let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        self.entries.len() * (size_of::<EnvironmentPageKey>() + size_of::<PageEntry>())
            + cache.order.capacity() * size_of::<EnvironmentPageKey>()
            + cache.pages.len()
                * (size_of::<EnvironmentPageKey>() + size_of::<Arc<EnvironmentPage>>())
            + cache.pages.values().map(|p| page_bytes(p)).sum::<usize>()
    }

    pub(crate) fn resident_pages(&self) -> usize {
        self.cache
            .lock()
            .map(|cache| cache.pages.len())
            .unwrap_or(0)
    }

    pub(crate) fn indexed_pages(&self) -> usize {
        self.entries.len()
    }

    /// Number of verified page payloads read after a cache miss.
    pub(crate) fn verified_page_loads(&self) -> u64 {
        self.verified_page_loads.load(Ordering::Relaxed)
    }
}

impl EnvironmentPageProvider for PageResidency {
    fn page(
        &self,
        key: EnvironmentPageKey,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<EnvironmentPage>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if let Ok(mut cache) = self.cache.lock()
            && let Some(page) = cache.pages.get(&key).cloned()
        {
            touch(&mut cache.order, key);
            return Ok(page);
        }
        let loading = std::time::Instant::now();
        let entry = self
            .entries
            .get(&key)
            .ok_or(EnvironmentPageError::Missing)?;
        let path = entry.path(&self.root, key);
        let bytes =
            read_bounded_file(&path, MAX_PAGE_BYTES, "environment page").map_err(map_read_error)?;
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        let page = decode_page(key, &bytes, self.hydrology.as_ref())
            .map_err(|_| EnvironmentPageError::Corrupt)?;
        if page
            .content_hash()
            .map_err(|_| EnvironmentPageError::Corrupt)?
            != entry.expected_hash
        {
            return Err(EnvironmentPageError::Corrupt);
        }
        self.verified_page_loads.fetch_add(1, Ordering::Relaxed);
        super::navigation::stream_lap(super::navigation::PAGE_STEP, loading);
        let page = Arc::new(page);
        let mut cache = self
            .cache
            .lock()
            .map_err(|_| EnvironmentPageError::Unavailable)?;
        cache_insert(&mut cache, key, page.clone())?;
        Ok(page)
    }
}

fn cache_insert(
    cache: &mut PageCache,
    key: EnvironmentPageKey,
    page: Arc<EnvironmentPage>,
) -> Result<(), EnvironmentPageError> {
    cache.pages.insert(key, page);
    touch(&mut cache.order, key);
    while cache.pages.len() > MAX_RESIDENT_ENVIRONMENT_PAGES {
        let Some(evicted) = cache.order.pop_front() else {
            return Err(EnvironmentPageError::Unavailable);
        };
        if evicted != key {
            cache.pages.remove(&evicted);
        }
    }
    Ok(())
}

fn scan_layer(
    root: &Path,
    layer: PageLayer,
    field: &FieldPyramid,
    entries: &mut BTreeMap<EnvironmentPageKey, PageEntry>,
    heights: &mut HeightRange,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), MapStoreError> {
    let directory = root.join(layer.directory_name());
    for (level, metadata) in field.levels.iter().enumerate() {
        let side = u16::from(ENVIRONMENT_PAGE_SAMPLES);
        let count = metadata.samples_per_axis.div_ceil(side);
        let mut digest = PageRootBuilder::new(layer, usize::from(count).pow(2))
            .map_err(|error| invalid(&directory, error))?;
        for y in 0..count {
            for x in 0..count {
                if cancelled() {
                    return Err(MapStoreError::Cancelled);
                }
                if entries.len().saturating_add(1) > MAX_PAGE_INDEX_BYTES / PAGE_INDEX_ENTRY_BYTES {
                    return Err(invalid(&directory, "prepared page index exceeds its bound"));
                }
                let key = EnvironmentPageKey {
                    layer,
                    level: level as u8,
                    x,
                    y,
                };
                let path = directory.join(format!("{level}-{x}-{y}.json"));
                let bytes = read_bounded_file(&path, MAX_PAGE_BYTES, "environment page")?;
                let page =
                    decode_page(key, &bytes, None).map_err(|reason| invalid(&path, reason))?;
                let expected_dimensions = (
                    (metadata.samples_per_axis - x * side).min(side) as u8,
                    (metadata.samples_per_axis - y * side).min(side) as u8,
                );
                if page_dimensions(&page) != expected_dimensions {
                    return Err(invalid(&path, "page dimensions do not match its index"));
                }
                let hash = page.content_hash().map_err(|error| invalid(&path, error))?;
                digest.push(hash).map_err(|error| invalid(&path, error))?;
                heights.include(&page);
                if entries
                    .insert(
                        key,
                        PageEntry {
                            expected_hash: hash,
                        },
                    )
                    .is_some()
                {
                    return Err(invalid(&directory, "duplicate prepared page coordinate"));
                }
            }
        }
        if digest
            .finish()
            .map_err(|error| invalid(&directory, error))?
            != metadata.ordered_page_root
        {
            return Err(invalid(
                &directory,
                "pages do not reproduce the indexed root",
            ));
        }
    }
    Ok(())
}

fn scan_evidence_layer(
    root: &Path,
    layer: PageLayer,
    hydrology: &(aoe_map::HydrologyEvidenceIndex, u64),
    entries: &mut BTreeMap<EnvironmentPageKey, PageEntry>,
    heights: &mut HeightRange,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), MapStoreError> {
    let (index, _) = hydrology;
    let axis = index.samples_per_axis;
    let expected_root = if layer == PageLayer::HydrologyEvidence {
        index.hydrology_page_root
    } else {
        index.modern_land_cover_page_root
    };
    let directory = root.join(layer.directory_name());
    let side = usize::from(ENVIRONMENT_PAGE_SAMPLES);
    let count = usize::from(axis).div_ceil(side);
    let mut digest = PageRootBuilder::new(layer, count.saturating_mul(count))
        .map_err(|error| invalid(&directory, error))?;
    for y in 0..count {
        for x in 0..count {
            if cancelled() {
                return Err(MapStoreError::Cancelled);
            }
            if entries.len().saturating_add(1) > MAX_PAGE_INDEX_BYTES / PAGE_INDEX_ENTRY_BYTES {
                return Err(invalid(&directory, "prepared page index exceeds its bound"));
            }
            let key = EnvironmentPageKey {
                layer,
                level: 0,
                x: x as u16,
                y: y as u16,
            };
            let path = directory.join(format!("0-{x}-{y}.json"));
            let bytes = read_bounded_file(&path, MAX_PAGE_BYTES, "environment page")?;
            let page = decode_page(key, &bytes, Some(hydrology))
                .map_err(|reason| invalid(&path, reason))?;
            let width = (usize::from(axis) - x * side).min(side) as u8;
            let height = (usize::from(axis) - y * side).min(side) as u8;
            if page_dimensions(&page) != (width, height) {
                return Err(invalid(
                    &path,
                    "typed page dimensions do not match its index",
                ));
            }
            let hash = page.content_hash().map_err(|error| invalid(&path, error))?;
            digest.push(hash).map_err(|error| invalid(&path, error))?;
            heights.include(&page);
            if entries
                .insert(
                    key,
                    PageEntry {
                        expected_hash: hash,
                    },
                )
                .is_some()
            {
                return Err(invalid(&directory, "duplicate prepared page coordinate"));
            }
        }
    }
    if digest
        .finish()
        .map_err(|error| invalid(&directory, error))?
        != expected_root
    {
        return Err(invalid(
            &directory,
            "typed pages do not reproduce the indexed root",
        ));
    }
    Ok(())
}

impl PageEntry {
    fn path(&self, root: &Path, key: EnvironmentPageKey) -> PathBuf {
        root.join(key.layer.directory_name())
            .join(format!("{}-{}-{}.json", key.level, key.x, key.y))
    }
}

fn decode_page(
    key: EnvironmentPageKey,
    bytes: &[u8],
    hydrology: Option<&(aoe_map::HydrologyEvidenceIndex, u64)>,
) -> Result<EnvironmentPage, String> {
    let page = match key.layer {
        PageLayer::Elevation => {
            serde_json::from_slice::<ElevationPage>(bytes).map(EnvironmentPage::Elevation)
        }
        PageLayer::Water => serde_json::from_slice::<WaterPage>(bytes).map(EnvironmentPage::Water),
        PageLayer::Vegetation => {
            serde_json::from_slice::<PotentialBiomePage>(bytes).map(EnvironmentPage::Vegetation)
        }
        PageLayer::HistoricalLandUse => serde_json::from_slice::<HistoricalLandUsePage>(bytes)
            .map(EnvironmentPage::HistoricalLandUse),
        PageLayer::HydrologyEvidence => serde_json::from_slice::<HydrologyEvidencePage>(bytes)
            .map(EnvironmentPage::HydrologyEvidence),
        PageLayer::ModernLandCover => serde_json::from_slice::<ModernLandCoverPage>(bytes)
            .map(EnvironmentPage::ModernLandCover),
    }
    .map_err(|_| "page JSON is invalid")?;
    if page.key() != key {
        return Err("page coordinates are invalid".to_owned());
    }
    if let EnvironmentPage::HydrologyEvidence(page) = &page {
        let (index, tiles) = hydrology.ok_or("hydrology page has no package context")?;
        index
            .validate_page(page, *tiles)
            .map_err(|error| error.to_string())?;
    } else {
        page.validate().map_err(|error| error.to_string())?;
    }
    Ok(page)
}

/// One decoded page, including its shared allocation and sample arrays.
fn page_bytes(page: &EnvironmentPage) -> usize {
    fn bytes<T>(v: &Vec<T>) -> usize {
        v.capacity() * size_of::<T>()
    }
    size_of::<EnvironmentPage>()
        + 2 * size_of::<usize>()
        + match page {
            EnvironmentPage::Elevation(p) => bytes(&p.geographic_height_centimeters),
            EnvironmentPage::Water(p) => {
                bytes(&p.ocean_coverage_percent) + bytes(&p.inland_coverage_percent)
            }
            EnvironmentPage::Vegetation(p) => bytes(&p.potential_biome_class),
            EnvironmentPage::HistoricalLandUse(p) => {
                bytes(&p.crop_percent)
                    + bytes(&p.grazing_percent)
                    + bytes(&p.population_pressure_per_square_kilometer)
                    + bytes(&p.coverage)
            }
            EnvironmentPage::HydrologyEvidence(p) => {
                bytes(&p.kind)
                    + bytes(&p.method)
                    + bytes(&p.river_segments)
                    + p.water_model.as_ref().map_or(0, |model| {
                        bytes(&model.kind)
                            + bytes(&model.surface_level_centimeters)
                            + bytes(&model.flow_direction)
                            + bytes(&model.provenance)
                    })
            }
            EnvironmentPage::ModernLandCover(p) => bytes(&p.worldcover_class),
        }
}

fn page_dimensions(page: &EnvironmentPage) -> (u8, u8) {
    match page {
        EnvironmentPage::Elevation(page) => (page.width, page.height),
        EnvironmentPage::Water(page) => (page.width, page.height),
        EnvironmentPage::Vegetation(page) => (page.width, page.height),
        EnvironmentPage::HistoricalLandUse(page) => (page.width, page.height),
        EnvironmentPage::HydrologyEvidence(page) => (page.width, page.height),
        EnvironmentPage::ModernLandCover(page) => (page.width, page.height),
    }
}

fn touch(order: &mut VecDeque<EnvironmentPageKey>, key: EnvironmentPageKey) {
    // Terrain repeatedly reads the newest few pages. Search from that end
    // without changing the unique-key LRU order or its residency bound.
    if let Some(index) = order.iter().rposition(|candidate| *candidate == key) {
        order.remove(index);
    }
    order.push_back(key);
}

fn map_read_error(error: MapStoreError) -> EnvironmentPageError {
    match error {
        MapStoreError::Io(error) if error.kind() == io::ErrorKind::NotFound => {
            EnvironmentPageError::Missing
        }
        MapStoreError::InvalidPackage { .. } | MapStoreError::Json(_) => {
            EnvironmentPageError::Corrupt
        }
        MapStoreError::Io(_) | MapStoreError::TooManyPackages => EnvironmentPageError::Unavailable,
        MapStoreError::Cancelled => EnvironmentPageError::Cancelled,
    }
}

fn invalid(path: &Path, reason: impl std::fmt::Display) -> MapStoreError {
    MapStoreError::InvalidPackage {
        path: path.to_owned(),
        reason: reason.to_string(),
    }
}

#[cfg(test)]
#[path = "tests/cache.rs"]
mod tests;
