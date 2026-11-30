use super::river_geometry::{RiverReachGeometry, river_reach_geometry};
use crate::{
    GeodataError,
    hydrology::{HydrologyKind, MAX_PAGE_FEATURES, MAX_PAGE_GEOMETRY_BYTES},
};
use gdal::{
    Dataset, DatasetOptions, GdalOpenFlags,
    spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef},
    vector::{FieldValue, LayerAccess},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(in crate::hydrology) struct VectorFeature {
    pub(in crate::hydrology) geometry: gdal::vector::Geometry,
    pub(in crate::hydrology) kind: HydrologyKind,
    pub(in crate::hydrology) river_reach: Option<RiverReachGeometry>,
}

pub(in crate::hydrology) type VectorBounds = (f64, f64, f64, f64);

pub(in crate::hydrology) fn intersects(bounds: VectorBounds, extent: crate::RiverExtent) -> bool {
    bounds.0 <= extent.max_longitude
        && bounds.2 >= extent.min_longitude
        && bounds.1 <= extent.max_latitude
        && bounds.3 >= extent.min_latitude
}

/// Query a projected page including its channel halo, with edge midpoints to
/// account for curvature. Split longitude windows at the antimeridian.
pub(in crate::hydrology) fn projected_query_bounds(
    [west, bottom, east, top]: [f64; 4],
    transform: &CoordTransform,
) -> Result<Vec<VectorBounds>, GeodataError> {
    let mut longitude = [west, (west + east) / 2.0, east].repeat(3);
    let mut latitude = [
        bottom,
        bottom,
        bottom,
        (bottom + top) / 2.0,
        (bottom + top) / 2.0,
        (bottom + top) / 2.0,
        top,
        top,
        top,
    ];
    transform
        .transform_coords(&mut longitude, &mut latitude, &mut [])
        .map_err(|_| GeodataError::Coordinate)?;
    page_bounds(&longitude, &latitude)
}

pub(super) fn page_bounds(
    longitude: &[f64],
    latitude: &[f64],
) -> Result<Vec<VectorBounds>, GeodataError> {
    if longitude.is_empty() || longitude.len() != latitude.len() {
        return Err(GeodataError::Preparation(
            "hydrology page has no coordinates",
        ));
    }
    if longitude
        .iter()
        .chain(latitude)
        .any(|value| !value.is_finite())
    {
        return Err(GeodataError::Coordinate);
    }
    let anchor = longitude[0];
    let unwrapped = longitude.iter().copied().map(|lon| match lon - anchor {
        delta if delta > 180.0 => lon - 360.0,
        delta if delta < -180.0 => lon + 360.0,
        _ => lon,
    });
    let padding = 0.01;
    let west = unwrapped.clone().fold(f64::INFINITY, f64::min) - padding;
    let east = unwrapped.fold(f64::NEG_INFINITY, f64::max) + padding;
    let south = (latitude.iter().copied().fold(f64::INFINITY, f64::min) - padding).max(-90.0);
    let north = (latitude.iter().copied().fold(f64::NEG_INFINITY, f64::max) + padding).min(90.0);
    if east - west >= 180.0 {
        // A page containing a pole can cover every longitude.
        return Ok(vec![(-180.0, south, 180.0, north)]);
    }
    let west_wrapped = if west < -180.0 || west >= 180.0 {
        (west + 180.0).rem_euclid(360.0) - 180.0
    } else {
        west
    };
    let east = east + (west_wrapped - west);
    Ok(if east > 180.0 {
        vec![
            (-180.0, south, east - 360.0, north),
            (west_wrapped, south, 180.0, north),
        ]
    } else {
        vec![(west_wrapped, south, east, north)]
    })
}

pub(in crate::hydrology) fn open_vector_source(
    archive: &Path,
    member: &str,
) -> Result<Dataset, GeodataError> {
    let path = format!("/vsizip/{{{}}}/{}", archive.display(), member);
    let dataset = Dataset::open_ex(
        &path,
        DatasetOptions {
            open_flags: GdalOpenFlags::GDAL_OF_VECTOR,
            ..DatasetOptions::default()
        },
    )?;
    {
        let layer = dataset.layer(0)?;
        let spatial_ref = layer
            .spatial_ref()
            .ok_or(GeodataError::Preparation("hydrology vector CRS is missing"))?;
        if spatial_ref.auth_name().as_deref() != Some("EPSG") || spatial_ref.auth_code()? != 4326 {
            return Err(GeodataError::Preparation(
                "hydrology vector CRS is not EPSG:4326",
            ));
        }
    }
    Ok(dataset)
}

#[cfg(test)]
pub(in crate::hydrology) fn vector_features(
    dataset: &mut Dataset,
    bounds: (f64, f64, f64, f64),
    definition: &str,
    rivers: bool,
) -> Result<Vec<VectorFeature>, GeodataError> {
    vector_features_with(
        [&*dataset],
        &[bounds],
        &local_transform(definition)?,
        rivers.then_some(0.0),
    )
}

/// Query all archives under one page budget. A wrapped page can retrieve the
/// same feature through both longitude windows, so track FIDs per dataset.
pub(in crate::hydrology) fn vector_features_with<'a>(
    datasets: impl IntoIterator<Item = &'a Dataset>,
    bounds: &[VectorBounds],
    transform: &CoordTransform,
    river_floor: Option<f64>,
) -> Result<Vec<VectorFeature>, GeodataError> {
    let mut features = Vec::new();
    let mut geometry_bytes = 0;
    let rivers = river_floor.is_some();
    for dataset in datasets {
        let mut layer = dataset.layer(0)?;
        let extent = if rivers {
            let extent = layer.get_extent()?;
            Some(crate::RiverExtent {
                min_longitude: extent.MinX,
                max_longitude: extent.MaxX,
                min_latitude: extent.MinY,
                max_latitude: extent.MaxY,
            })
        } else {
            None
        };
        let discharge_column = river_floor
            .map(|_| layer.defn().field_index("DIS_AV_CMS"))
            .transpose()?;
        let mut visited = BTreeSet::new();
        for &(west, south, east, north) in bounds {
            if extent.is_some_and(|extent| !intersects((west, south, east, north), extent)) {
                continue;
            }
            layer.set_spatial_filter_rect(west, south, east, north);
            // OpenFileGDB can consume the filtered cursor during the count in
            // features(). Rewind using another handle before reading it.
            let iterator = layer.features();
            dataset.layer(0)?.reset_feature_reading();
            for feature in iterator {
                if bounds.len() > 1 && feature.fid().is_some_and(|id| !visited.insert(id)) {
                    continue;
                }
                if let (Some(column), Some(floor)) = (discharge_column, river_floor)
                    && feature
                        .field_as_double(column)?
                        .is_some_and(|discharge| discharge < floor)
                {
                    continue;
                }
                if features.len() >= MAX_PAGE_FEATURES {
                    return Err(GeodataError::Preparation(
                        "hydrology page has too many vector features",
                    ));
                }
                let Some(geometry) = feature.geometry() else {
                    continue;
                };
                let transformed = geometry.transform(transform)?;
                let retained_bytes = transformed.wkb()?.len();
                let kind = if rivers {
                    HydrologyKind::River
                } else {
                    let index = feature.field_index("Lake_type")?;
                    match feature.field(index)? {
                        Some(FieldValue::IntegerValue(1)) => HydrologyKind::Lake,
                        Some(FieldValue::IntegerValue(2)) => HydrologyKind::Reservoir,
                        Some(FieldValue::IntegerValue(3)) => HydrologyKind::RegulatedLake,
                        _ => HydrologyKind::UnknownWater,
                    }
                };
                let river_reach = if rivers {
                    river_reach_geometry(&feature, &transformed)
                } else {
                    None
                };
                let line_bytes = river_reach
                    .as_ref()
                    .map(|reach| {
                        reach
                            .line_points
                            .len()
                            .checked_mul(std::mem::size_of::<(f64, f64)>())
                            .ok_or(GeodataError::Preparation(
                                "HydroRIVERS line geometry size overflows",
                            ))
                    })
                    .transpose()?
                    .unwrap_or(0);
                let geometry = transformed;
                let retained_and_line_bytes =
                    retained_bytes
                        .checked_add(line_bytes)
                        .ok_or(GeodataError::Preparation(
                            "hydrology page geometry exceeds its memory bound",
                        ))?;
                geometry_bytes = checked_geometry_bytes(
                    geometry_bytes,
                    if rivers { retained_bytes } else { 0 },
                    retained_and_line_bytes,
                )?;
                features.push(VectorFeature {
                    geometry,
                    kind,
                    river_reach,
                });
            }
        }
    }
    if !rivers {
        return Ok(features);
    }
    let mut by_id: BTreeMap<u32, VectorFeature> = BTreeMap::new();
    for feature in features {
        let Some(reach) = &feature.river_reach else {
            continue;
        };
        match by_id.entry(reach.id) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(feature);
            }
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                let previous = entry.get().river_reach.as_ref().expect("indexed reach");
                // Prefer the copy with a downstream link over a regional outlet.
                // Matching copies keep the stable catalog order.
                if reach.next_down_id != 0 && previous.next_down_id == 0 {
                    entry.insert(feature);
                }
            }
        }
    }
    Ok(by_id.into_values().collect())
}

pub(in crate::hydrology) fn local_transform(
    definition: &str,
) -> Result<CoordTransform, GeodataError> {
    let mut source = SpatialRef::from_epsg(4326).map_err(|_| GeodataError::Projection)?;
    let mut target =
        SpatialRef::from_definition(definition).map_err(|_| GeodataError::Projection)?;
    source.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    target.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    CoordTransform::new(&source, &target).map_err(|_| GeodataError::Projection)
}

pub(super) fn checked_geometry_bytes(
    retained: usize,
    source: usize,
    buffered: usize,
) -> Result<usize, GeodataError> {
    retained
        .checked_add(source)
        .and_then(|value| value.checked_add(buffered))
        .filter(|value| *value <= MAX_PAGE_GEOMETRY_BYTES)
        .ok_or(GeodataError::Preparation(
            "hydrology page geometry exceeds its memory bound",
        ))
}
