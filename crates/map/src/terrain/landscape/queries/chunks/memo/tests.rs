use super::*;

#[path = "tests/chunk.rs"]
mod chunk;
use crate::{
    ElevationPage, EnvironmentPage, EnvironmentPageKey, EnvironmentPageProvider, FieldPyramid,
    PreparedEnvironment, PyramidLevel, Ratio,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Debug)]
struct Source {
    calls: AtomicUsize,
    side: u8,
    error: Option<EnvironmentPageError>,
}
impl EnvironmentPageProvider for Source {
    fn page(
        &self,
        key: EnvironmentPageKey,
        _: &dyn Fn() -> bool,
    ) -> Result<Arc<EnvironmentPage>, EnvironmentPageError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        if let Some(error) = self.error {
            return Err(error);
        }
        assert_eq!(key.layer, crate::PageLayer::Elevation);
        Ok(Arc::new(EnvironmentPage::Elevation(ElevationPage {
            level: 0,
            x: 0,
            y: 0,
            width: self.side,
            height: self.side,
            geographic_height_centimeters: vec![0; usize::from(self.side).pow(2)],
        })))
    }
}
fn generator(error: Option<EnvironmentPageError>) -> (MapChunkGenerator, Arc<Source>) {
    let source = Arc::new(Source {
        calls: AtomicUsize::new(0),
        side: 1,
        error,
    });
    let mut generator = MapChunkGenerator::new([17; 32], 1, 128);
    generator.provider = Some(source.clone());
    generator.provider_compression = Some(Ratio::new(1, 1).unwrap());
    generator.provider_environment = Some(Arc::new(PreparedEnvironment {
        samples_per_axis: 1,
        elevation: FieldPyramid {
            levels: vec![PyramidLevel {
                samples_per_axis: 1,
                ordered_page_root: [1; 32],
            }],
        },
        ..PreparedEnvironment::default()
    }));
    (generator, source)
}
