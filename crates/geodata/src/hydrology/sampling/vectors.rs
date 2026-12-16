use super::{
    ranked_rivers::{Rank, RankedRivers},
    river_geometry::{RiverReachGeometry, river_reach_geometry},
};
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

#[derive(Clone, Copy)]
pub(in crate::hydrology) enum VectorSelection {
    Lakes {
        minimum_area_km2: Option<f64>,
    },
    Rivers {
        minimum_discharge: f64,
        prioritize: bool,
    },
}

pub(in crate::hydrology) fn intersects(bounds: VectorBounds, extent: crate::RiverExtent) -> bool {
    bounds.0 <= extent.max_longitude
        && bounds.2 >= extent.min_longitude
        && bounds.1 <= extent.max_latitude
        && bounds.3 >= extent.min_latitude
}

/// Query a projected page including its channel halo, with edge midpoints to
/// account for curvature. Split longitude windows at the antimeridian.
pub(in crate::hydrology) fn projected_query_bounds(
    mut bounds: [f64; 4],
    transform: &CoordTransform,
    world_side: Option<f64>,
) -> Result<Vec<VectorBounds>, GeodataError> {
    if let Some(side) = world_side {
        let half = side / 2.0;
        bounds = bounds.map(|edge| edge.clamp(-half, half));
    }
    let [west, bottom, east, top] = bounds;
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
        if rivers {
            VectorSelection::Rivers {
                minimum_discharge: 0.0,
                prioritize: false,
            }
        } else {
            VectorSelection::Lakes {
                minimum_area_km2: None,
            }
        },
    )
}

/// Query all archives under one page budget. A wrapped page can retrieve the
/// same feature through both longitude windows, so track FIDs per dataset.
pub(in crate::hydrology) fn vector_features_with<'a>(
    datasets: impl IntoIterator<Item = &'a Dataset>,
    bounds: &[VectorBounds],
    transform: &CoordTransform,
    selection: VectorSelection,
) -> Result<Vec<VectorFeature>, GeodataError> {
    query_vector_features(datasets, bounds, transform, selection, None)
}

type LakeBatch<'a> = &'a mut dyn FnMut(Vec<VectorFeature>) -> Result<(), GeodataError>;

pub(in crate::hydrology) fn visit_lake_batches(
    dataset: &Dataset,
    bounds: &[VectorBounds],
    transform: &CoordTransform,
    minimum_area_km2: Option<f64>,
    visit: LakeBatch<'_>,
) -> Result<(), GeodataError> {
    let tail = query_vector_features(
        [dataset],
        bounds,
        transform,
        VectorSelection::Lakes { minimum_area_km2 },
        Some(&mut *visit),
    )?;
    visit(tail)
}

fn query_vector_features<'a>(
    datasets: impl IntoIterator<Item = &'a Dataset>,
    bounds: &[VectorBounds],
    transform: &CoordTransform,
    selection: VectorSelection,
    mut lake_batch: Option<LakeBatch<'_>>,
) -> Result<Vec<VectorFeature>, GeodataError> {
    let mut features = Vec::new();
    let mut geometry_bytes = 0_usize;
    let rivers = matches!(selection, VectorSelection::Rivers { .. });
    let mut ranked = matches!(
        selection,
        VectorSelection::Rivers {
            prioritize: true,
            ..
        }
    )
    .then(RankedRivers::default);
    let minimum = match selection {
        VectorSelection::Rivers {
            minimum_discharge, ..
        } => Some(("DIS_AV_CMS", minimum_discharge)),
        VectorSelection::Lakes { minimum_area_km2 } => {
            minimum_area_km2.map(|area| ("Lake_area", area))
        }
    };
    for (archive, dataset) in datasets.into_iter().enumerate() {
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
        let cutoff = minimum
            .map(|(field, floor)| {
                layer
                    .defn()
                    .field_index(field)
                    .map(|column| (column, floor))
            })
            .transpose()?;
        let reach_id_column = ranked
            .as_ref()
            .map(|_| layer.defn().field_index("HYRIV_ID"))
            .transpose()?;
        let mut visited = BTreeSet::new();
        for &(west, south, east, north) in bounds {
            if extent.is_some_and(|extent| !intersects((west, south, east, north), extent)) {
                continue;
            }
            // gdal's features() first calls try_feature_count(), which scans
            // the layer under the active spatial filter: per page that scan
            // cost more than reading the matches. Create the iterator
            // before installing the filter so its size-hint count is the
            // cheap unfiltered one (drivers answer it from metadata or not
            // at all), then set the filter and rewind through a second
            // handle to the same layer, as the count may move the cursor.
            // A previous page leaves its filter installed on this layer, so
            // clear it first or the count still runs under that filter.
            dataset.layer(0)?.clear_spatial_filter();
            let iterator = layer.features();
            let mut filtered = dataset.layer(0)?;
            filtered.set_spatial_filter_rect(west, south, east, north);
            filtered.reset_feature_reading();
            for feature in iterator {
                if bounds.len() > 1 && feature.fid().is_some_and(|id| !visited.insert(id)) {
                    continue;
                }
                let value = if let Some((column, floor)) = cutoff {
                    let value = feature.field_as_double(column)?;
                    if value.is_some_and(|value| value < floor) {
                        continue;
                    }
                    value
                } else {
                    None
                };
                let rank = if let (Some(id_column), Some(best)) = (reach_id_column, &ranked) {
                    let (Some(discharge), Some(id), Some(fid)) = (
                        value.filter(|value| value.is_finite() && *value >= 0.0),
                        feature.field_as_integer64(id_column)?,
                        feature.fid(),
                    ) else {
                        continue;
                    };
                    let rank = Rank::new(discharge, id, archive, fid);
                    if !best.can_improve(rank) {
                        continue;
                    }
                    Some(rank)
                } else {
                    None
                };
                if features.len() >= MAX_PAGE_FEATURES {
                    if let Some(visit) = &mut lake_batch {
                        visit(std::mem::take(&mut features))?;
                        geometry_bytes = 0;
                    } else {
                        return Err(GeodataError::Preparation(if rivers {
                            "hydrology page has too many river features"
                        } else {
                            "hydrology page has too many lake features"
                        }));
                    }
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
                let feature = VectorFeature {
                    geometry,
                    kind,
                    river_reach,
                };
                if let (Some(rank), Some(best)) = (rank, &mut ranked) {
                    if feature.river_reach.is_some() {
                        best.insert(rank, feature, retained_bytes, retained_and_line_bytes);
                    }
                    continue;
                }
                if geometry_bytes.saturating_add(retained_and_line_bytes) > MAX_PAGE_GEOMETRY_BYTES
                    && let Some(visit) = &mut lake_batch
                {
                    visit(std::mem::take(&mut features))?;
                    geometry_bytes = 0;
                }
                geometry_bytes = checked_geometry_bytes(
                    geometry_bytes,
                    if rivers { retained_bytes } else { 0 },
                    retained_and_line_bytes,
                )?;
                features.push(feature);
            }
        }
    }
    if !rivers {
        return Ok(features);
    }
    let features = ranked.map_or(features, RankedRivers::into_features);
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
