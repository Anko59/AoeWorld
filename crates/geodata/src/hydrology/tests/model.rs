use super::*;
use aoe_map::HydrologyEvidenceMethod;

fn pages_for_axis(axis: u16, kinds: &[HydrologyKind]) -> Vec<HydrologyPage> {
    let page_count = axis.div_ceil(PAGE);
    (0..page_count)
        .flat_map(|y| (0..page_count).map(move |x| (x, y)))
        .map(|(x, y)| {
            let width = (axis - x * PAGE).min(PAGE) as u8;
            let height = (axis - y * PAGE).min(PAGE) as u8;
            let mut page_kinds = Vec::new();
            let mut methods = Vec::new();
            for local_y in 0..u16::from(height) {
                for local_x in 0..u16::from(width) {
                    let global = usize::from(y * PAGE + local_y) * usize::from(axis)
                        + usize::from(x * PAGE + local_x);
                    let kind = kinds[global];
                    page_kinds.push(kind as u8);
                    methods.push(match kind {
                        HydrologyKind::Land | HydrologyKind::Shallow => {
                            HydrologyEvidenceMethod::WorldCoverClass
                        }
                        HydrologyKind::Ocean => HydrologyEvidenceMethod::OverviewOcean,
                        HydrologyKind::Lake
                        | HydrologyKind::Reservoir
                        | HydrologyKind::RegulatedLake
                        | HydrologyKind::UnknownWater => HydrologyEvidenceMethod::HydroLakesExtent,
                        HydrologyKind::River => {
                            HydrologyEvidenceMethod::HydroRiversBufferedCorridor
                        }
                        HydrologyKind::NoEvidence => HydrologyEvidenceMethod::None,
                    } as u8);
                }
            }
            HydrologyPage {
                river_segments: Vec::new(),
                level: 0,
                x,
                y,
                width,
                height,
                kind: page_kinds,
                method: methods,
                water_model: None,
            }
        })
        .collect()
}

fn elevation_pages(axis: u16, value: i32) -> Vec<ElevationPage> {
    let page_count = axis.div_ceil(PAGE);
    (0..page_count)
        .flat_map(|y| (0..page_count).map(move |x| (x, y)))
        .map(|(x, y)| {
            let width = (axis - x * PAGE).min(PAGE) as u8;
            let height = (axis - y * PAGE).min(PAGE) as u8;
            ElevationPage {
                level: 0,
                x,
                y,
                width,
                height,
                geographic_height_centimeters: vec![
                    value;
                    usize::from(width) * usize::from(height)
                ],
            }
        })
        .collect()
}

fn modeled_cell(pages: &[HydrologyPage], axis: u16, x: u16, y: u16) -> (u8, Option<i32>, u8, u8) {
    assert!(x < axis && y < axis);
    let page = pages
        .iter()
        .find(|page| page.x == x / PAGE && page.y == y / PAGE)
        .expect("model page");
    let index = usize::from(y % PAGE) * usize::from(page.width) + usize::from(x % PAGE);
    let model = page.water_model.as_ref().expect("model output");
    (
        model.kind[index],
        model.surface_level_centimeters[index],
        model.flow_direction[index],
        model.provenance[index],
    )
}

#[test]
fn lakes_across_pages_share_one_level_and_river_junction_is_continuous() {
    let axis = 65;
    let mut kinds = vec![HydrologyKind::Land; usize::from(axis).pow(2)];
    let index = |x: u16, y: u16| usize::from(y) * usize::from(axis) + usize::from(x);
    kinds[index(63, 32)] = HydrologyKind::Lake;
    kinds[index(64, 32)] = HydrologyKind::Lake;
    kinds[index(62, 32)] = HydrologyKind::River;
    kinds[index(63, 31)] = HydrologyKind::Reservoir;
    kinds[index(0, 0)] = HydrologyKind::Ocean;
    let mut pages = pages_for_axis(axis, &kinds);
    let correction =
        WaterCorrectionDocument::empty(MapRequest::default(), axis).expect("empty corrections");
    let model = prepare_water_model(
        MapRequest::default(),
        &mut pages,
        &elevation_pages(axis, 1_234),
        correction,
    )
    .expect("water model");
    model.validate().expect("model index");
    for (x, y) in [(63, 32), (64, 32)] {
        let (kind, level, direction, provenance) = modeled_cell(&pages, axis, x, y);
        assert_eq!(kind, HydrologyKind::Lake as u8);
        assert_eq!(level, Some(1_234));
        assert_eq!(direction, WaterFlowDirection::Unknown as u8);
        assert_eq!(provenance, WaterModelProvenance::ModelledLakeSurface as u8);
    }
    let (river, river_level, river_flow, _) = modeled_cell(&pages, axis, 62, 32);
    assert_eq!(river, HydrologyKind::River as u8);
    assert_eq!(river_level, Some(1_234));
    assert_eq!(river_flow, WaterFlowDirection::Unknown as u8);
    let (ocean, ocean_level, _, ocean_provenance) = modeled_cell(&pages, axis, 0, 0);
    assert_eq!(ocean, HydrologyKind::Ocean as u8);
    assert_eq!(ocean_level, Some(0));
    assert_eq!(
        ocean_provenance,
        WaterModelProvenance::ModelledOceanSurface as u8
    );
    let (reservoir, level, _, provenance) = modeled_cell(&pages, axis, 63, 31);
    assert_eq!(reservoir, HydrologyKind::Reservoir as u8);
    assert_eq!(level, None);
    assert_eq!(provenance, WaterModelProvenance::EvidenceOnly as u8);
    for page in &pages {
        page.validate().expect("modeled evidence page");
    }
}

#[test]
fn processing_order_does_not_change_model_pages_or_roots() {
    let axis = 65;
    let mut kinds = vec![HydrologyKind::Land; usize::from(axis).pow(2)];
    kinds[32 * usize::from(axis) + 63] = HydrologyKind::Lake;
    kinds[32 * usize::from(axis) + 64] = HydrologyKind::Lake;
    let mut first = pages_for_axis(axis, &kinds);
    let mut second = first.clone();
    second.reverse();
    let elevation = elevation_pages(axis, 777);
    let corrections =
        WaterCorrectionDocument::empty(MapRequest::default(), axis).expect("empty corrections");
    prepare_water_model(
        MapRequest::default(),
        &mut first,
        &elevation,
        corrections.clone(),
    )
    .expect("first model");
    prepare_water_model(MapRequest::default(), &mut second, &elevation, corrections)
        .expect("second model");
    assert_eq!(
        aoe_map::ordered_hydrology_page_root(&first).expect("first root"),
        aoe_map::ordered_hydrology_page_root(&second).expect("second root")
    );
}

#[test]
fn conflicting_river_profile_keeps_fixed_lake_junction_and_drops_direction() {
    let axis = 4;
    let index = |x: u16, y: u16| usize::from(y) * usize::from(axis) + usize::from(x);
    let mut kinds = vec![HydrologyKind::Land; usize::from(axis).pow(2)];
    kinds[index(1, 1)] = HydrologyKind::Lake;
    kinds[index(2, 1)] = HydrologyKind::River;
    kinds[index(3, 1)] = HydrologyKind::River;
    let mut pages = pages_for_axis(axis, &kinds);
    let mut elevation = elevation_pages(axis, 10);
    elevation[0].geographic_height_centimeters[index(3, 1)] = 20;
    let mut topology = vec![None; kinds.len()];
    topology[index(2, 1)] = Some(crate::hydrology::RiverTopologyCell {
        reach_id: 10,
        next_down_id: 20,
        distance_to_sink_centimeters: 300,
    });
    topology[index(3, 1)] = Some(crate::hydrology::RiverTopologyCell {
        reach_id: 20,
        next_down_id: 0,
        distance_to_sink_centimeters: 200,
    });
    let corrections =
        WaterCorrectionDocument::empty(MapRequest::default(), axis).expect("empty corrections");
    prepare_water_model_with_river_topology(
        MapRequest::default(),
        &mut pages,
        &elevation,
        corrections,
        Some(&crate::hydrology::RiverTopologyGrid { cells: topology }),
    )
    .expect("water model with contradictory profile");

    let junction = modeled_cell(&pages, axis, 2, 1);
    assert_eq!(junction.1, Some(10));
    assert_eq!(junction.2, WaterFlowDirection::Unknown as u8);
    assert_eq!(
        junction.3,
        WaterModelProvenance::ModelledJunctionSurface as u8
    );
    assert_eq!(modeled_cell(&pages, axis, 3, 1).1, Some(20));
}
