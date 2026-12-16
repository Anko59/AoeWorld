use super::helpers::{load_page, page_index, source_coordinate};
use super::surface;
use crate::{
    ENVIRONMENT_PAGE_SAMPLES, EnvironmentPage, EnvironmentPageError, EnvironmentPageKey,
    HydrologyKind, HydrologyObservation, PageLayer, Provenance, Ratio, SurfaceKind, TileSurface,
    WaterKind, WaterModelProvenance,
};
use aoe_core::TileCoord;

pub(super) type ModeledWater = (HydrologyKind, Option<i32>, WaterModelProvenance);
type TypedWaterEvidence = (
    Option<HydrologyObservation>,
    Option<u8>,
    Option<ModeledWater>,
);

pub(super) fn sample_typed_evidence(
    generator: &super::MapChunkGenerator,
    samples: u16,
    tile: TileCoord,
    with_cover: bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<TypedWaterEvidence, EnvironmentPageError> {
    let (source_x, source_y) = source_coordinate(tile.x, tile.y, samples, generator.width_tiles)?;
    let x = source_x / u16::from(ENVIRONMENT_PAGE_SAMPLES);
    let y = source_y / u16::from(ENVIRONMENT_PAGE_SAMPLES);
    let observation_page = load_page(
        generator,
        EnvironmentPageKey {
            layer: PageLayer::HydrologyEvidence,
            level: 0,
            x,
            y,
        },
        cancelled,
    )?;
    let observation_page = match observation_page.as_ref() {
        EnvironmentPage::HydrologyEvidence(page) => page,
        _ => return Err(EnvironmentPageError::Corrupt),
    };
    let index = page_index(
        observation_page.width,
        observation_page.height,
        source_x,
        source_y,
    )?;
    let observation = observation_page
        .observation(index)
        .map_err(|_| EnvironmentPageError::Corrupt)?;
    let class = if with_cover {
        let cover_page = load_page(
            generator,
            EnvironmentPageKey {
                layer: PageLayer::ModernLandCover,
                level: 0,
                x,
                y,
            },
            cancelled,
        )?;
        let cover_page = match cover_page.as_ref() {
            EnvironmentPage::ModernLandCover(page) => page,
            _ => return Err(EnvironmentPageError::Corrupt),
        };
        if (cover_page.width, cover_page.height)
            != (observation_page.width, observation_page.height)
        {
            return Err(EnvironmentPageError::Corrupt);
        }
        Some(
            cover_page
                .class_at(index)
                .map_err(|_| EnvironmentPageError::Corrupt)?,
        )
    } else {
        None
    };
    Ok((
        Some(observation),
        class,
        modeled_at(observation_page, index)?,
    ))
}

/// Modeled water of one evidence cell, if the page carries a water model.
pub(super) fn modeled_at(
    page: &crate::HydrologyEvidencePage,
    index: usize,
) -> Result<Option<ModeledWater>, EnvironmentPageError> {
    page.water_model
        .as_ref()
        .map(|model| {
            let kind = model
                .kind_at(index)
                .map_err(|_| EnvironmentPageError::Corrupt)?;
            let level = *model
                .surface_level_centimeters
                .get(index)
                .ok_or(EnvironmentPageError::Corrupt)?;
            let provenance = model
                .provenance
                .get(index)
                .copied()
                .ok_or(EnvironmentPageError::Corrupt)?
                .try_into()
                .map_err(|_| EnvironmentPageError::Corrupt)?;
            Ok::<_, EnvironmentPageError>((kind, level, provenance))
        })
        .transpose()
}

pub(super) fn apply_to_tile(
    modeled: Option<ModeledWater>,
    compression: Ratio,
    water: &mut WaterKind,
    game_height_level: &mut i16,
    surface_kind: &mut TileSurface,
    water_provenance: &mut Provenance,
) {
    let Some((kind, surface_level, provenance)) = modeled else {
        flatten_water_surface(water, game_height_level, surface_kind);
        return;
    };
    match kind {
        HydrologyKind::Ocean => {
            *water = WaterKind::Ocean;
            if let Some(level) = surface_level {
                *game_height_level = super::super::quantize_game_height(level, compression);
                *surface_kind = surface::from_heights([level; 4], compression);
            }
            *water_provenance = match provenance {
                WaterModelProvenance::EvidenceOnly => Provenance::SourceDerived,
                WaterModelProvenance::GeographicCorrection => Provenance::HistoricallyCorrected,
                WaterModelProvenance::ModelledOceanSurface => Provenance::ModelDerived,
                WaterModelProvenance::ModelledLakeSurface
                | WaterModelProvenance::ModelledRiverSurface => Provenance::SourceDerived,
                WaterModelProvenance::ModelledJunctionSurface => Provenance::ModelDerived,
            };
        }
        HydrologyKind::Lake => {
            *water = WaterKind::Lake;
            if let Some(level) = surface_level {
                *game_height_level = super::super::quantize_game_height(level, compression);
                *surface_kind = surface::from_heights([level; 4], compression);
            }
            *water_provenance = match provenance {
                WaterModelProvenance::EvidenceOnly => Provenance::SourceDerived,
                WaterModelProvenance::ModelledLakeSurface => Provenance::ModelDerived,
                WaterModelProvenance::GeographicCorrection => Provenance::HistoricallyCorrected,
                WaterModelProvenance::ModelledOceanSurface
                | WaterModelProvenance::ModelledRiverSurface
                | WaterModelProvenance::ModelledJunctionSurface => Provenance::SourceDerived,
            };
        }
        HydrologyKind::River => {
            *water = WaterKind::River;
            if let Some(level) = surface_level {
                *game_height_level = super::super::quantize_game_height(level, compression);
                *surface_kind = surface::from_heights([level; 4], compression);
            }
            *water_provenance = match provenance {
                WaterModelProvenance::EvidenceOnly => Provenance::SourceDerived,
                WaterModelProvenance::ModelledLakeSurface => Provenance::ModelDerived,
                WaterModelProvenance::GeographicCorrection => Provenance::HistoricallyCorrected,
                WaterModelProvenance::ModelledOceanSurface => Provenance::SourceDerived,
                WaterModelProvenance::ModelledJunctionSurface
                | WaterModelProvenance::ModelledRiverSurface => Provenance::ModelDerived,
            };
        }
        HydrologyKind::Land if provenance == WaterModelProvenance::GeographicCorrection => {
            *water = WaterKind::None;
            *water_provenance = Provenance::HistoricallyCorrected;
        }
        HydrologyKind::Land
        | HydrologyKind::Shallow
        | HydrologyKind::Reservoir
        | HydrologyKind::UnknownWater
        | HydrologyKind::RegulatedLake
        | HydrologyKind::NoEvidence => {}
    }
    flatten_water_surface(water, game_height_level, surface_kind);
}

/// Water displays as one flat surface at its water level, never as the
/// bathymetry underneath it: a modeled level stands, the ocean takes sea
/// level, and any other unmodeled water takes its quantized centre height.
/// The geographic centre height (depth data for ships) is untouched.
fn flatten_water_surface(
    water: &WaterKind,
    game_height_level: &mut i16,
    surface_kind: &mut TileSurface,
) {
    if *water == WaterKind::None {
        return;
    }
    if *water == WaterKind::Ocean {
        *game_height_level = 0;
    }
    surface_kind.corner_game_height_levels = [*game_height_level; 4];
    surface_kind.kind = SurfaceKind::Plateau;
}
