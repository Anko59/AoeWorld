use super::*;
use crate::{
    EnvironmentPage, EnvironmentPageError, EnvironmentPageKey, EnvironmentPageProvider,
    FieldPyramid, PyramidLevel, ordered_page_root,
};
use std::{collections::BTreeMap, sync::Arc};

#[path = "elevation_interpolation/modeled_water.rs"]
mod modeled_water;
#[derive(Debug)]
struct Pages(BTreeMap<EnvironmentPageKey, Arc<EnvironmentPage>>);

impl EnvironmentPageProvider for Pages {
    fn page(
        &self,
        key: EnvironmentPageKey,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<EnvironmentPage>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        self.0
            .get(&key)
            .cloned()
            .ok_or(EnvironmentPageError::Missing)
    }
}

fn pyramid_levels(mut axis: u16) -> Vec<PyramidLevel> {
    let mut levels = Vec::new();
    loop {
        levels.push(PyramidLevel {
            samples_per_axis: axis,
            ordered_page_root: [u8::try_from(levels.len() + 1).expect("small test pyramid"); 32],
        });
        if axis == 1 {
            break;
        }
        axis = axis.div_ceil(2);
    }
    levels
}

fn odd_axis_data() -> (
    PreparedEnvironment,
    BTreeMap<EnvironmentPageKey, Arc<EnvironmentPage>>,
) {
    let mut page_index = BTreeMap::new();
    for page_y in 0..2_u16 {
        for page_x in 0..2_u16 {
            let width = if page_x == 0 { 64 } else { 1 };
            let height = if page_y == 0 { 64 } else { 1 };
            let page = ElevationPage {
                level: 0,
                x: page_x,
                y: page_y,
                width,
                height,
                geographic_height_centimeters: (0..u16::from(height))
                    .flat_map(|y| {
                        (0..u16::from(width))
                            .map(move |x| i32::from(page_x * 64 + x + page_y * 64 + y) * 20)
                    })
                    .collect(),
            };
            page_index.insert(
                EnvironmentPageKey {
                    layer: crate::PageLayer::Elevation,
                    level: 0,
                    x: page_x,
                    y: page_y,
                },
                Arc::new(EnvironmentPage::Elevation(page)),
            );
        }
    }
    let environment = PreparedEnvironment {
        samples_per_axis: 65,
        geographic_millimeters_per_sample: 2_000,
        page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
        elevation: FieldPyramid {
            levels: pyramid_levels(65),
        },
        water: None,
        vegetation: None,
        historical_land_use: None,
        hydrology_evidence: None,
    };
    (environment, page_index)
}

fn odd_axis_generator(
    pages: BTreeMap<EnvironmentPageKey, Arc<EnvironmentPage>>,
) -> MapChunkGenerator {
    let (environment, _) = odd_axis_data();
    MapChunkGenerator::new([5; 32], 1, 65)
        .with_page_provider(
            Ratio::new(1, 1).expect("ratio"),
            environment,
            Arc::new(Pages(pages)),
        )
        .expect("provider")
}

#[test]
fn provider_interpolates_across_page_seams_on_odd_source_axes() {
    let (_, page_index) = odd_axis_data();
    let generator = odd_axis_generator(page_index);
    let before_seam = generator
        .tile_at_with_cancel(TileCoord::new(63, 0), &|| false)
        .expect("page zero tile")
        .expect("tile");
    let after_seam = generator
        .tile_at_with_cancel(TileCoord::new(64, 0), &|| false)
        .expect("page one tile")
        .expect("tile");
    assert_eq!(
        before_seam.surface.corner_game_height_levels[1],
        after_seam.surface.corner_game_height_levels[0]
    );
    assert_eq!(before_seam.geographic_height_centimeters, 1_260);
    assert_eq!(after_seam.geographic_height_centimeters, 1_280);
}

#[test]
fn provider_reports_missing_corrupt_and_cancelled_neighbor_pages() {
    let (_, mut pages) = odd_axis_data();
    let neighbor = EnvironmentPageKey {
        layer: crate::PageLayer::Elevation,
        level: 0,
        x: 1,
        y: 0,
    };
    pages.remove(&neighbor);
    let missing = odd_axis_generator(pages);
    assert_eq!(
        missing.tile_at_with_cancel(TileCoord::new(63, 0), &|| false),
        Err(EnvironmentPageError::Missing)
    );

    let (_, mut pages) = odd_axis_data();
    pages.insert(
        neighbor,
        Arc::new(EnvironmentPage::Elevation(ElevationPage {
            level: 0,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            geographic_height_centimeters: vec![0],
        })),
    );
    let corrupt = odd_axis_generator(pages);
    assert_eq!(
        corrupt.tile_at_with_cancel(TileCoord::new(63, 0), &|| false),
        Err(EnvironmentPageError::Corrupt)
    );

    let (_, pages) = odd_axis_data();
    let cancelled = odd_axis_generator(pages);
    assert_eq!(
        cancelled.tile_at_with_cancel(TileCoord::new(63, 0), &|| true),
        Err(EnvironmentPageError::Cancelled)
    );
}
