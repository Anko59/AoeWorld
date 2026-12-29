use super::*;
use crate::landscape_patches::{Opening, Patches};
use crate::{Provenance, SurfaceDiagonal, SurfaceKind, TileSurface};

fn base() -> Tile {
    Tile {
        geographic_height_centimeters: 100,
        game_height_level: 0,
        surface: TileSurface {
            corner_game_height_levels: [0; 4],
            kind: SurfaceKind::Plateau,
            triangulation: SurfaceDiagonal::NorthwestSoutheast,
        },
        material: GroundMaterial::TemperateGrass,
        biome: Biome::Temperate,
        vegetation_provenance: Provenance::SourceDerived,
        water: WaterKind::None,
        elevation_provenance: Provenance::SourceDerived,
        water_provenance: Provenance::SourceDerived,
        hydrology_observation: None,
        modern_land_cover_class: None,
        passable: true,
    }
}

fn input(tile: Tile, history: LandUse, reservations: Reservations) -> Input {
    assess(tile, 1000, history, reservations)
        .expect("valid policy")
        .input
}

#[test]
fn shared_exclusions_remove_tree_canopy_and_floor_together_before_filtering() {
    let patches = Patches::new([17; 32], 1);
    for (history, reservations) in [
        (LandUse::Nonland, Reservations::default()),
        (
            LandUse::Unobserved,
            Reservations {
                resource_approach: true,
                ..Reservations::default()
            },
        ),
        (
            LandUse::Crop,
            Reservations {
                start: true,
                ..Reservations::default()
            },
        ),
    ] {
        let assessment = input(base(), history, reservations);
        assert!(!assessment.eligible);
        for x in 0..128 {
            let sample = patches.sample(x, 10, |_, _| assessment, |_, _| 1000);
            assert!(!sample.tree);
            assert_eq!(sample.canopy_per_thousand, 0);
            assert_eq!(sample.forest_floor_per_thousand, 0);
        }
    }
    let mut retained = 0;
    for y in 0..128 {
        for x in 0..128 {
            let sample = patches.sample(
                x,
                y,
                |nx, _| {
                    let reservations = Reservations {
                        start: nx.rem_euclid(32) < 8,
                        ..Reservations::default()
                    };
                    input(base(), LandUse::Uncleared, reservations)
                },
                |_, _| 1000,
            );
            if x % 32 < 8 {
                assert!(!sample.tree);
                assert_eq!(sample.forest_floor_per_thousand, 0);
            } else {
                retained += usize::from(sample.tree);
                assert_eq!(sample.canopy_per_thousand, sample.forest_floor_per_thousand);
            }
        }
    }
    assert!(retained > 100, "mask must not silently remove every forest");
}

#[test]
fn routes_are_corridors_cleared_only_inside_large_forests() {
    let patches = Patches::new([17; 32], 1);
    let route = Reservations {
        route: true,
        ..Reservations::default()
    };
    let corridor = input(base(), LandUse::Uncleared, route);
    assert!(corridor.eligible && corridor.corridor);
    let plain = input(base(), LandUse::Uncleared, Reservations::default());
    let (mut cleared, mut kept) = (0, 0);
    for y in 0..384 {
        for x in 0..384 {
            // Groves only: a route changes nothing.
            assert_eq!(
                patches.sample(x, y, |_, _| corridor, |_, _| 300),
                patches.sample(x, y, |_, _| plain, |_, _| 300)
            );
            let large = patches.sample(x, y, |_, _| corridor, |_, _| 1000);
            if patches
                .sample(x, y, |_, _| plain, |_, _| 1000)
                .canopy_per_thousand
                > 0
            {
                if large.opening == Opening::Trail {
                    cleared += 1;
                    assert_eq!((large.tree, large.canopy_per_thousand), (false, 0));
                } else {
                    kept += 1;
                }
            }
        }
    }
    assert!(cleared > 10_000, "routes clear large forests: {cleared}");
    assert!(
        kept > 1_000,
        "groves beside large forests stay solid: {kept}"
    );
}
