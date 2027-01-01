use aoe_map::{ELEVATION_LEVEL_CENTIMETERS, EnvironmentPage, MapRequest, Ratio};

/// Lowest and highest geographic height of the pages one opening scan decoded:
/// every level-zero elevation sample and every modeled water surface. Overview
/// levels do not count.
#[derive(Debug)]
pub(super) struct HeightRange {
    minimum: i32,
    maximum: i32,
    elevation_maximum: Option<i32>,
}

impl HeightRange {
    pub(super) fn new() -> Self {
        Self {
            minimum: i32::MAX,
            maximum: i32::MIN,
            elevation_maximum: None,
        }
    }

    /// Adds one validated page. A hydrology page has a water model exactly when
    /// its index does; decoding refuses any other.
    pub(super) fn include(&mut self, page: &EnvironmentPage) {
        match page {
            EnvironmentPage::Elevation(page) if page.level == 0 => {
                for &height in &page.geographic_height_centimeters {
                    self.minimum = self.minimum.min(height);
                    self.maximum = self.maximum.max(height);
                    self.elevation_maximum =
                        Some(self.elevation_maximum.unwrap_or(height).max(height));
                }
            }
            EnvironmentPage::HydrologyEvidence(page) => {
                if let Some(model) = &page.water_model {
                    self.extend(model.surface_level_centimeters.iter().flatten().copied());
                }
            }
            _ => {}
        }
    }

    /// Enclose the sampled levels and the relief added by terrain composition.
    pub(super) fn levels(&self, request: MapRequest) -> Option<(i16, i16)> {
        (self.minimum <= self.maximum).then(|| {
            // Only land is sculpted. A higher lake still bounds the scene
            // without gaining the uplift a second time.
            let maximum = quantize_height(self.maximum, request.compression);
            let raised = self.elevation_maximum.map_or(maximum, |height| {
                request.maximum_surface_level(quantize_height(height, request.compression))
            });
            (
                quantize_height(self.minimum, request.compression),
                maximum.max(raised),
            )
        })
    }

    fn extend(&mut self, heights: impl Iterator<Item = i32>) {
        for height in heights {
            self.minimum = self.minimum.min(height);
            self.maximum = self.maximum.max(height);
        }
    }
}

fn quantize_height(height: i32, compression: Ratio) -> i16 {
    let denominator =
        i64::from(ELEVATION_LEVEL_CENTIMETERS).saturating_mul(i64::from(compression.numerator));
    let level = i64::from(height).saturating_mul(i64::from(compression.denominator)) / denominator;
    level.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16
}
