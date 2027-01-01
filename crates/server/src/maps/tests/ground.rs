use super::*;
use aoe_map::{GroundMaterial, Provenance};

fn land(material: GroundMaterial, palette: EcologicalPalette, water: WaterKind) -> RasterSurface {
    RasterSurface {
        cliff: false,
        water,
        water_provenance: Provenance::Procedural,
        historical_land_use: aoe_map::historical_parcels::LandUse::Crop,
        canopy_strength: 800,
        material,
        palette,
        geographic_height_centimeters: 0,
    }
}

fn shown(material: GroundMaterial, palette: EcologicalPalette) -> Option<u8> {
    let kind = sheet(&land(material, palette, WaterKind::None));
    kind.checked_sub(1).map(|at| SHEETS[usize::from(at)])
}

#[test]
fn far_land_names_the_sheet_the_close_view_draws() {
    use EcologicalPalette::{DryScrub, Temperate};
    use GroundMaterial as G;
    // Trees and parcels over the ground do not change what it is.
    assert_eq!(shown(G::WornGrass, Temperate), Some(14));
    assert_eq!(shown(G::TemperateGrass, Temperate), Some(0));
    assert_eq!(shown(G::TemperateGrass, DryScrub), Some(1));
    assert_eq!(shown(G::ForestFloor, Temperate), Some(0));
    assert_eq!(shown(G::Mud, Temperate), Some(2));
    assert_eq!(shown(G::Ice, Temperate), Some(7));
    assert_eq!(shown(G::Shore, Temperate), None);
    let river = land(G::Dirt, Temperate, WaterKind::River);
    assert_eq!(sheet(&river), 0);
}

#[test]
fn every_land_byte_fits_under_the_ridge_light() {
    assert!(SHEETS.len() <= 15);
}

#[test]
fn cliff_flag_survives_aggregation_without_marking_loose_rock() {
    for tiles in [1, 4, 16, 64, 256] {
        let tile = aoe_map::WalkCell {
            passable: true,
            walkable_surface: true,
            game_height_level: 0,
            mud: false,
            node: None,
        };
        let mut sample = Sample::default();
        for _ in 1..tiles {
            sample.add(tile, WaterKind::None);
        }
        let mut loose = sample;
        loose.add(
            aoe_map::WalkCell {
                passable: false,
                ..tile
            },
            WaterKind::None,
        );
        let mut wall = sample;
        wall.add(
            aoe_map::WalkCell {
                passable: false,
                walkable_surface: false,
                ..tile
            },
            WaterKind::None,
        );
        assert!((1..=127).contains(&loose.rock()));
        assert_eq!(wall.rock(), 128 | loose.rock());
    }
}
