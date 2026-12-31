//! Border probes shared by the three renderer pixel tests. Synthetic flat
//! frames only: any colour between two materials is the blend itself.
use super::{layer, noise, rank, weights};
#[path = "coast.rs"]
pub(crate) mod coast;
#[path = "../../tests/shore_gap.rs"]
pub(crate) mod gap;
#[path = "../../tests/junction.rs"]
pub(crate) mod junction;
use crate::surface_mesh::{
    ProjectedSurfaceTriangle, apply_terrain_textures, landscape, projected_surface_triangles,
};
use crate::{
    AtlasAddress, GameArt, GameFrame, SceneCamera, SceneTerrain, SceneTerrainAppearance,
    SceneTerrainSurface,
};

/// Art groups: grass, dry grass, dirt, sand, native rock, water, forest floor.
const COLORS: [[u8; 4]; 9] = [
    [40, 170, 30, 255],
    [150, 150, 60, 255],
    [180, 130, 70, 255],
    [230, 200, 140, 255],
    [155, 120, 95, 255],
    [30, 90, 200, 255],
    [110, 65, 25, 255],
    [230, 235, 240, 255],
    [75, 120, 170, 255],
];
/// Columns of scene material, west to east: the last one continues eastwards.
/// Case 5 is a forest (material 6, full floor) against sand; case 6 has three
/// materials meeting within one tile column.
const STRIPS: [&[u8]; 10] = [
    &[0, 3],
    &[2, 4],
    &[7, 1],
    &[0, 8],
    &[9, 3],
    &[6, 3],
    &[2, 3, 0],
    &[4, 7],
    &[7, 8],
    &[0, 17],
];
pub(crate) const CASES: usize = STRIPS.len();
pub(crate) const PROBES: [[u32; 2]; 10] = [
    [8, 64],
    [20, 64],
    [32, 64],
    [44, 64],
    [56, 64],
    [68, 64],
    [80, 64],
    [92, 64],
    [104, 64],
    [116, 64],
];

fn frame(group: usize) -> GameFrame {
    GameFrame {
        stream: 0,
        atlas: AtlasAddress {
            page: 0,
            uv: [2 + 8 * group as u32, 4, 5, 3].map(|value| value as f32 / 2048.0),
        },
        size: [96.0, 48.0],
        anchor: [48.0, 24.0],
    }
}

pub(crate) fn art() -> GameArt {
    let mut terrain: [Vec<GameFrame>; 16] = Default::default();
    for group in [0, 1, 2, 3, 4, 5, 6] {
        terrain[group] = vec![frame(group)];
    }
    GameArt {
        pick_masks: Default::default(),
        resident: Vec::new(),
        resident_shadows: Vec::new(),
        building_clocks: Vec::new(),
        environment: Default::default(),
        actors: Vec::new(),
        actor_rows: Vec::new(),
        buildings: std::array::from_fn(|_| Vec::new()),
        village: Default::default(),
        fishing: Default::default(),
        compositions: Vec::new(),
        foundation: (vec![frame(2)], None),
        walking: Vec::new(),
        standing: Vec::new(),
        grass: terrain[0].clone(),
        terrain,
        terrain_topology: [None; 16],
        water_depth: Default::default(),
        resources: Default::default(),
        tree_shadows: Vec::new(),
        tree_families: Default::default(),
        scenery: Default::default(),
    }
}

pub(crate) fn atlas() -> Vec<u8> {
    atlas_for(&art())
}

fn snow_art() -> GameArt {
    let mut art = art();
    art.terrain[11] = vec![frame(7)];
    art.water_depth[2].0 = vec![frame(8)];
    art
}

pub(crate) fn snow_atlas() -> Vec<u8> {
    atlas_for(&snow_art())
}

fn atlas_for(art: &GameArt) -> Vec<u8> {
    let mut atlas = vec![0; crate::GAME_ATLAS_BYTES];
    for (group, color) in COLORS.iter().enumerate() {
        for y in 4..7 {
            for x in 2 + 8 * group..7 + 8 * group {
                atlas[(y * 2048 + x) * 4..][..4].copy_from_slice(color);
            }
        }
    }
    assert_eq!(crate::write_terrain_directory(art, &mut atlas), Ok(()));
    atlas
}

pub(crate) fn camera(case: usize) -> SceneCamera {
    SceneCamera {
        center: [if case == 6 { 0.6 } else { 0.1 }, -0.2],
        zoom: 0.5,
        viewport: [128.0; 2],
        focus_elevation_meters: 0.0,
    }
}

/// The scene material of tile column `x`: strips start at column -1.
fn material(case: usize, x: i32) -> u8 {
    let strips = STRIPS[case];
    strips[(x + 1).clamp(0, strips.len() as i32 - 1) as usize]
}

pub(crate) fn terrain(case: usize) -> Vec<SceneTerrain> {
    (-8..8)
        .flat_map(|y| {
            (-8..8).map(move |x| {
                let material = material(case, x);
                SceneTerrain {
                    position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
                    material,
                    elevation_meters: 0.0,
                    surface: SceneTerrainSurface::flat(0.0),
                    appearance: Some(SceneTerrainAppearance {
                        road: 0,
                        canopy_strength: 0,
                        floor_strength: if material == 6 { 1000 } else { 0 },
                        palette: 5,
                        exposure: 0,
                        height_band: 0,
                    }),
                }
            })
        })
        .collect()
}

pub(crate) fn scene(case: usize) -> Vec<ProjectedSurfaceTriangle> {
    let mut faces = projected_surface_triangles(&terrain(case), camera(case));
    apply_terrain_textures(&mut faces, &art());
    faces
}

/// A coplanar sand beach against shallow lake water, with ordinary map metadata.
pub(crate) fn shore_terrain() -> Vec<SceneTerrain> {
    let mut samples = terrain(0);
    for sample in &mut samples {
        let wet = sample.position[0] >= 0.0;
        sample.material = if wet { 10 } else { 3 };
        sample.surface.water = u8::from(wet);
    }
    samples
}

pub(crate) const SHORE_PROBES: [[u32; 2]; 5] = [[8, 64], [44, 64], [64, 64], [84, 64], [116, 64]];

pub(crate) fn shore_scene(zoom: f64) -> Vec<ProjectedSurfaceTriangle> {
    let mut view = camera(0);
    view.zoom = zoom;
    let mut faces = projected_surface_triangles(&shore_terrain(), view);
    apply_terrain_textures(&mut faces, &art());
    faces
}

/// Flat authored colours isolate the shoreline blend from texture detail.
/// Require pure sand and water away from the border and an opaque mixture
/// inside the band, without prescribing its exact noisy shape or packet format.
pub(crate) fn assert_shore(pixels: [[u8; 4]; 5]) {
    let (sand, water) = (COLORS[3], COLORS[5]);
    for (actual, expected) in [(pixels[0], sand), (pixels[4], water)] {
        for c in 0..4 {
            assert!(
                actual[c].abs_diff(expected[c]) <= 2,
                "pure shore sheet: {actual:?}"
            );
        }
    }
    assert!(pixels.iter().all(|pixel| pixel[3] == 255));
    assert!(
        pixels[1..4].iter().any(|pixel| {
            pixel[0] > water[0] + 5
                && pixel[0] < sand[0] - 5
                && pixel[1] > water[1] + 5
                && pixel[1] < sand[1] - 5
                && pixel[2] > sand[2] + 5
                && pixel[2] < water[2] - 5
        }),
        "shallow water must fade over sand across the tile border: {pixels:?}"
    );
}

pub(crate) fn snow_scene(case: usize) -> Vec<ProjectedSurfaceTriangle> {
    let mut faces = projected_surface_triangles(&terrain(case), camera(case));
    apply_terrain_textures(&mut faces, &snow_art());
    // Exercise the mixed ramp shader on flat geometry to isolate colour from
    // projection: authored mountain relief must match the unshaded pure tops.
    if case == 7 {
        for face in faces.iter_mut().filter(|face| face.mix != [0; 6]) {
            face.tint = 1;
        }
    }
    faces
}

/// The flat colour a scene material shows on its own.
fn color(material: u8) -> [f32; 4] {
    let group = match material {
        13 => 1,
        14 | 15 => 0,
        16 => 3,
        7 | 9 | 17 => 2,
        8 => 5,
        6 => 0,
        material => usize::from(material),
    };
    layer(COLORS[group], material)
}

/// Independent of the mesh: columns depend on x only, so every share is the
/// linear interpolation of its two neighbouring vertex columns.
pub(crate) fn expected(case: usize, probe: usize) -> [u8; 4] {
    expected_for(case, probe, false)
}

fn expected_for(case: usize, probe: usize, native_snow: bool) -> [u8; 4] {
    let color = |material| {
        if native_snow && material == 7 {
            // Authored soft snow stays distinct from the frozen-water sheet.
            COLORS[7].map(f32::from)
        } else if native_snow && material == 8 {
            COLORS[8].map(f32::from)
        } else {
            color(material)
        }
    };
    let camera = camera(case);
    let [x, y] = PROBES[probe];
    let world = aoe_core::Camera {
        center: camera.center,
        zoom: camera.zoom,
        viewport: camera.viewport,
        focus_elevation_meters: 0.0,
    }
    .screen_to_world(aoe_core::ScreenPoint {
        x: f64::from(x) + 0.5,
        y: f64::from(y) + 0.5,
    });
    let column = world[0].floor() as i32;
    let along = (world[0] - f64::from(column)) as f32;
    let quantized = |sum: u32| ((sum * 255 + 1) / 2) as u8;
    // Share of `wanted` at a vertex column: its two incident tile columns.
    let at = |vertex: i32, wanted: &dyn Fn(u8) -> bool| {
        f32::from(quantized(
            u32::from(wanted(material(case, vertex - 1)))
                + u32::from(wanted(material(case, vertex))),
        )) / 255.0
    };
    let share = |wanted: &dyn Fn(u8) -> bool| {
        at(column, wanted) + (at(column + 1, wanted) - at(column, wanted)) * along
    };
    let sheet = |material: u8| if material == 6 { 0 } else { material };
    let mut order = STRIPS[case].iter().map(|m| sheet(*m)).collect::<Vec<_>>();
    order.sort_by_key(|material| rank(*material));
    order.dedup();
    let tile = [column, world[1].floor() as i32];
    let noise = noise(tile, [along, (world[1] - world[1].floor()) as f32]);
    let over = order[order.len() - 1];
    let over_share = share(&|m| sheet(m) == over);
    // Three sheets take the middle layer; otherwise it is the forest-floor bed.
    let (middle, weights) = if order.len() == 3 {
        let middle_share = share(&|m| sheet(m) == order[1]);
        (
            color(order[1]),
            weights([over_share, middle_share, 0.0], true, noise),
        )
    } else {
        (
            layer(COLORS[6], 6),
            weights([over_share, 0.0, share(&|m| m == 6)], false, noise),
        )
    };
    landscape::blend(
        [color(order[0]), middle, color(over)],
        weights,
        0,
        1 | 5 << 1,
    )
}

pub(crate) fn assert_probe(case: usize, probe: usize, actual: [u8; 4], tolerance: u8) {
    let expected = expected(case, probe);
    for channel in 0..4 {
        assert!(
            actual[channel].abs_diff(expected[channel]) <= tolerance,
            "case {case} probe {:?}: {actual:?}, expected {expected:?}",
            PROBES[probe]
        );
    }
}

/// Along the probe row: both pure sheets appear, some pixels lie strictly
/// between them, and no neighbouring pixels jump as a hard tile edge would.
pub(crate) fn assert_soft(case: usize, pixel: &dyn Fn(u32, u32) -> [u8; 4]) {
    let row = (4..124).map(|x| pixel(x, 64)).collect::<Vec<_>>();
    let (first, last) = (row[0], row[row.len() - 1]);
    assert_ne!(first, last, "case {case}: two sheets");
    let span = (0..3)
        .map(|c| first[c].abs_diff(last[c]))
        .max()
        .unwrap_or(0);
    let between = row.iter().filter(|p| **p != first && **p != last).count();
    assert!(between >= 6, "case {case}: {between} blended pixels");
    for pair in row.windows(2) {
        let step = (0..3)
            .map(|c| pair[0][c].abs_diff(pair[1][c]))
            .max()
            .unwrap_or(0);
        assert!(
            u32::from(step) * 3 <= u32::from(span) * 2,
            "case {case}: hard step {pair:?}"
        );
    }
}

/// Ice stays blue; soft snow keeps its authored white across mixed edges.
pub(crate) fn assert_snow_probe(case: usize, probe: usize, actual: [u8; 4]) {
    let expected = expected_for(case, probe, true);
    for channel in 0..4 {
        assert!(
            actual[channel].abs_diff(expected[channel]) <= 2,
            "native snow case {case} probe {probe}: {actual:?}, expected {expected:?}"
        );
    }
}

/// Three rectangular strips, each a full tile. Flat art isolates the soil
/// mask, linked canopy and unchanged water coverage at identical world coordinates.
pub(crate) fn margins() -> (Vec<u8>, Vec<ProjectedSurfaceTriangle>) {
    let mut art = art();
    art.foundation.0 = vec![frame(0)];
    let atlas = atlas_for(&art);
    let mut faces = Vec::new();
    for (row, (word, layers)) in [
        (15 | 16 | 256, [17, 2, 17]),
        (1, [0, 6, 0]),
        (13, [3, 10, 3]),
    ]
    .into_iter()
    .enumerate()
    {
        for mut face in crate::surface_mesh::floor::faces(true) {
            for p in &mut face.points {
                let x = (p.screen.x - 16.) / 96.;
                let y = (p.screen.y - 16.) / 96.;
                p.world = [x, y, 0.];
                p.screen.y = 16. + 32. * (row as f64 + y);
            }
            face.material = layers[0];
            face.texture_mode = crate::surface_mesh::directory::TILED;
            face.texture_materials = Some(layers);
            face.appearance = word;
            face.floor_strengths = (row != 0).then_some([128; 3]);
            faces.push(face);
        }
    }
    (atlas, faces)
}

pub(crate) const MARGIN_PROBES: [[u32; 2]; 5] = [[16, 32], [25, 32], [64, 32], [65, 64], [65, 96]];

pub(crate) fn assert_margins(pixels: [[u8; 4]; 5]) {
    // At (65.5, 64.5) and (65.5, 96.5) the ripple is 0.20371.
    // The litter share is 0.594 and the unchanged water share is 0.508.
    let expected = [
        [179, 130, 70, 255],
        [98, 153, 47, 255],
        [40, 170, 30, 255],
        [75, 100, 24, 255],
        [128, 144, 170, 255],
    ];
    for ((p, got), want) in MARGIN_PROBES.into_iter().zip(pixels).zip(expected) {
        assert!(
            got.into_iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 2),
            "{p:?}: {got:?}, expected {want:?}"
        );
    }
}
