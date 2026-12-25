//! Who would settle where: the score that draws the starts.
use super::super::welcome::welcome;
use super::*;
use crate::Biome;

fn people(population_pressure: u16) -> Option<HistoricalLandUseObservation> {
    Some(HistoricalLandUseObservation {
        crop_percent: 0,
        grazing_percent: 0,
        population_pressure,
        coverage: None,
    })
}

#[test]
fn ice_desert_peaks_and_empty_jungle_welcome_nobody() {
    for biome in [Biome::Desert, Biome::Tundra, Biome::Alpine, Biome::Polar] {
        assert_eq!(welcome(biome, 0, people(40)), 0);
    }
    assert_eq!(welcome(Biome::Tropical, 0, people(0)), 0);
    assert_eq!(welcome(Biome::Steppe, 480_000, people(2)), 0);
}

#[test]
fn settled_mild_land_comes_before_thin_land() {
    let order = [
        welcome(Biome::Steppe, 0, people(0)),
        welcome(Biome::Steppe, 0, people(1)),
        welcome(Biome::Tropical, 0, people(4)),
        welcome(Biome::Temperate, 0, people(1)),
        welcome(Biome::Woodland, 0, people(16)),
    ];
    assert!(order[0] > 0);
    assert!(order.is_sorted_by(|a, b| a < b), "{order:?}");
    assert_eq!(order[4], 1000);
}
