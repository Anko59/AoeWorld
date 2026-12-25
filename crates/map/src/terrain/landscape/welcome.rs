//! How well a piece of land receives a people in the year 600: its climate
//! (wood, food and room to build follow it) and how many people really lived
//! there. Players start on welcoming land first.
use super::{MapChunkGenerator, provider};
use crate::{Biome, EnvironmentPageError, HistoricalLandUseObservation};
use aoe_core::TileCoord;

/// Above this nothing grows: the high plateaus and peaks.
const BARREN_HEIGHT_CENTIMETERS: i32 = 420_000;

/// 0 (nobody starts here) to 1000.
pub(crate) fn welcome(
    biome: Biome,
    height_centimeters: i32,
    history: Option<HistoricalLandUseObservation>,
) -> u16 {
    let people = history.map_or(0, |observed| u32::from(observed.population_pressure));
    let climate = match biome {
        Biome::Temperate | Biome::Woodland => 800,
        Biome::Savanna => 500,
        // The jungle without people is its core.
        Biome::Tropical if people > 0 => 350,
        Biome::Boreal => 300,
        Biome::Steppe => 250,
        Biome::Tropical | Biome::Desert | Biome::Tundra | Biome::Alpine | Biome::Polar => return 0,
    };
    if height_centimeters > BARREN_HEIGHT_CENTIMETERS {
        return 0;
    }
    // Thin land without people stays possible, seldom.
    let climate = if people == 0 { climate / 5 } else { climate };
    // Nobody per square kilometre adds nothing, 4 add 300, 16 or more add 600.
    let settled = (people * 22_500).isqrt().min(600);
    (climate + settled).min(1000) as u16
}

impl MapChunkGenerator {
    /// The welcome of the land at `tile`, water or not. `None` on a map without
    /// a vegetation source, where no place is known to be better than another.
    pub fn welcome_at_with_cancel(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<u16>, EnvironmentPageError> {
        if let Some(cut) = &self.cut {
            return match cut.global(tile) {
                Some(global) => cut.source.welcome_at_with_cancel(global, cancelled),
                None => Ok(None),
            };
        }
        let biome = if self.provider.is_some() {
            if self
                .provider_environment
                .as_ref()
                .is_none_or(|environment| environment.vegetation.is_none())
            {
                return Ok(None);
            }
            provider::sample_biome(self, tile, cancelled)?
        } else if self.biome.is_some() {
            self.sample_biome(tile)
        } else {
            return Ok(None);
        };
        let Some(height) = self.geographic_height_at_with_cancel(tile, cancelled)? else {
            return Ok(None);
        };
        let history = self.land_use_observation_at(tile, cancelled)?;
        Ok(Some(welcome(biome, height, history)))
    }
}
