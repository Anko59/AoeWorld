//! The retained river network uses the same geographic criterion at every scale.
use super::super::super::hydrology_sampling::VectorFeature;
use super::super::channels::{MAX_PAGE_SEGMENT_BYTES, segments};
use super::*;

pub(super) fn river_features(
    directory: &TestDirectory,
    reaches: &[(i64, f64, f64)],
) -> Vec<VectorFeature> {
    let mut rivers = river_dataset(directory, reaches);
    let definition =
        crate::local_aeqd_definition(request().center_latitude_e7, request().center_longitude_e7);
    vector_features(&mut rivers, (-180.0, -90.0, 180.0, 90.0), &definition, true).expect("reaches")
}

fn river_dataset(directory: &TestDirectory, reaches: &[(i64, f64, f64)]) -> Dataset {
    let path = directory.path("cutoff-rivers.gpkg");
    let dataset = vector_dataset(&path, "rivers", OGRwkbGeometryType::wkbLineString);
    {
        let layer = dataset.layer(0).expect("river layer");
        layer
            .create_defn_fields(&[
                ("HYRIV_ID", OGRFieldType::OFTInteger64),
                ("NEXT_DOWN", OGRFieldType::OFTInteger64),
                ("DIST_DN_KM", OGRFieldType::OFTReal),
                ("DIS_AV_CMS", OGRFieldType::OFTReal),
            ])
            .expect("river fields");
        for &(id, discharge, north) in reaches {
            let mut feature = Feature::new(layer.defn()).expect("river feature");
            feature.set_field_integer64(0, id).expect("id");
            feature.set_field_integer64(1, 0).expect("downstream");
            feature.set_field_double(2, 1.0).expect("distance");
            feature.set_field_double(3, discharge).expect("discharge");
            let line = line_wkt((-3_000.0, north), (3_000.0, north));
            feature
                .set_geometry(Geometry::from_wkt(&line).expect("line"))
                .expect("geometry");
            feature.create(&layer).expect("write reach");
        }
    }
    drop(dataset);
    Dataset::open(path).expect("open rivers")
}

#[test]
fn the_same_landscape_keeps_the_same_rivers_at_different_compressions() {
    let directory = TestDirectory::new();
    let discharges = [0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 20.0, 100.0];
    let reaches = discharges
        .iter()
        .enumerate()
        .map(|(i, d)| (i as i64 + 1, *d, -2_000.0 + 400.0 * i as f64))
        .collect::<Vec<_>>();
    let bounds = [-15_000.0, -15_000.0, 15_000.0, 15_000.0];
    let features = river_features(&directory, &reaches);
    let kept_at = |tiles| {
        segments(&features, 30_000.0, tiles, bounds, None)
            .expect("segments")
            .iter()
            .map(|s| s.width_units)
            .collect::<std::collections::BTreeSet<_>>()
    };
    let representative = kept_at(500);
    assert!(!representative.is_empty());
    assert_eq!(kept_at(1500), representative);
    assert_eq!(kept_at(125), representative);
    assert_eq!(kept_at(62), representative);
}

#[test]
fn an_over_budget_page_keeps_the_highest_discharge_reaches_in_a_fixed_order() {
    let directory = TestDirectory::new();
    let total = aoe_map::MAX_RIVER_SEGMENTS_PER_PAGE + 76;
    // Discharge rises with the index and so does the northing, so the lowest
    // discharges are the first in file order: arbitrary truncation would keep them.
    let reaches = (0..total)
        .map(|i| {
            (
                i as i64 + 1,
                1.0 + i as f64 / 10.0,
                -11_000.0 + 20.0 * i as f64,
            )
        })
        .collect::<Vec<_>>();
    let features = river_features(&directory, &reaches);
    let bounds = [-15_000.0, -15_000.0, 15_000.0, 15_000.0];
    let kept = segments(&features, 30_000.0, 500, bounds, None)
        .expect("an over-budget page is capped, not rejected");
    assert!(kept.len() <= aoe_map::MAX_RIVER_SEGMENTS_PER_PAGE);
    assert!(
        kept.len() > 300,
        "the cap keeps a dense page, not an empty one"
    );
    let json = kept
        .iter()
        .map(|s| serde_json::to_vec(s).unwrap().len() + 1)
        .sum::<usize>();
    assert!(
        json <= MAX_PAGE_SEGMENT_BYTES,
        "serialized segments stay inside the page budget"
    );
    let units = 256.0 / 60.0;
    let mut index = kept
        .iter()
        .map(|s| ((26_000.0 - f64::from(s.start[1]) / units) / 20.0).round() as i64)
        .collect::<Vec<_>>();
    index.sort_unstable();
    assert_eq!(
        index,
        ((total - kept.len()) as i64..total as i64).collect::<Vec<_>>()
    );
    assert_eq!(
        segments(&features, 30_000.0, 500, bounds, None).expect("repeat"),
        kept,
        "the cap is deterministic"
    );
}

#[test]
fn a_page_with_more_reaches_than_its_feature_budget_keeps_the_strongest() {
    use super::super::super::MAX_PAGE_FEATURES;
    use super::super::super::hydrology_sampling::{local_transform, vector_features_with};
    let directory = TestDirectory::new();
    let total = MAX_PAGE_FEATURES + 5;
    let reaches = (0..total)
        .map(|i| (i as i64 + 1, 1.0 + i as f64, -1_000.0 + 0.1 * i as f64))
        .collect::<Vec<_>>();
    let rivers = river_dataset(&directory, &reaches);
    let definition =
        crate::local_aeqd_definition(request().center_latitude_e7, request().center_longitude_e7);
    let kept = vector_features_with(
        [&rivers],
        &[(-180.0, -90.0, 180.0, 90.0)],
        &local_transform(&definition).expect("transform"),
        super::super::river_selection(),
    )
    .expect("a dense coarse page is ranked, not rejected");
    assert_eq!(kept.len(), MAX_PAGE_FEATURES);
    let weakest = kept
        .iter()
        .filter_map(|feature| feature.river_reach.as_ref())
        .map(|reach| reach.discharge)
        .fold(f64::INFINITY, f64::min);
    assert_eq!(weakest, 6.0, "the five weakest reaches are dropped");
}
