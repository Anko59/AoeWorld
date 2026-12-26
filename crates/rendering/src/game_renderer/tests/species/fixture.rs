//! Synthetic family art/pixels only; no private source pixels or packing proof.
use super::*;

pub(crate) const CLEAR: [u8; 4] = [41, 74, 36, 255];
pub(crate) const PROBES: [[u32; 2]; 4] = [[60, 40], [68, 40], [66, 66], [74, 66]];

pub(crate) fn camera() -> SceneCamera {
    SceneCamera {
        center: [0.5; 2],
        zoom: 1.0,
        viewport: [128.0; 2],
        focus_elevation_meters: 0.0,
    }
}
pub(crate) fn resource(family: u8, variant: u8) -> SceneResource {
    SceneResource {
        highlight: 0,
        id: 7,
        position: [0.5; 2],
        kind: 1,
        visual_variant: variant,
        visual_family: family,
        elevation_meters: 0.0,
    }
}
pub(crate) fn frame(x: usize) -> GameFrame {
    GameFrame {
        stream: 0,
        atlas: crate::AtlasAddress {
            page: 2,
            uv: [x as f32 / 2048.0, 0.0, 16.0 / 2048.0, 32.0 / 2048.0],
        },
        size: [16.0, 32.0],
        anchor: [8.0, 32.0],
    }
}
pub(crate) fn art() -> GameArt {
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
        foundation: Default::default(),
        walking: Vec::new(),
        standing: Vec::new(),
        grass: Vec::new(),
        terrain: Default::default(),
        terrain_topology: [None; 16],
        water_depth: Default::default(),
        resources: std::array::from_fn(|kind| {
            if kind == 1 {
                (0..14).map(|i| frame(640 + i * 16)).collect()
            } else {
                vec![frame(640)]
            }
        }),
        tree_shadows: (0..14).map(|i| frame(896 + i * 16)).collect(),
        tree_families: [
            (0..9).map(|i| frame(i * 16)).collect(),
            (0..13).map(|i| frame(192 + i * 16)).collect(),
        ],
        scenery: Default::default(),
    }
}
pub(crate) fn atlas() -> Vec<u8> {
    let mut bytes = vec![0; crate::GAME_ATLAS_BYTES];
    for (start, count, color) in [
        (0, 9, [0, 255, 0, 255]),
        (192, 13, [255, 0, 255, 255]),
        (640, 14, [255, 0, 0, 255]),
        (896, 14, [0, 0, 255, 255]),
    ] {
        for i in 0..count {
            for y in 0..32 {
                for x in 0..8 {
                    let offset =
                        crate::GAME_ATLAS_PAGE_BYTES * 2 + (y * 2048 + start + i * 16 + x) * 4;
                    bytes[offset..offset + 4].copy_from_slice(&color);
                }
            }
        }
    }
    bytes
}
pub(crate) fn drawn(
    art: &GameArt,
    resources: &[SceneResource],
) -> Vec<(Sprite, GameFrame, f64, u64)> {
    world_sprite_frames(art, &[], resources, &[], camera(), 0)
}
pub(crate) fn expected(family: u8) -> [[u8; 4]; 4] {
    [
        if family == 2 {
            [0, 255, 0, 255]
        } else {
            [255, 0, 255, 255]
        },
        CLEAR,
        [33, 59, 29, 255],
        CLEAR,
    ]
}

/// Portable dressing fixture: opaque pixels at the ground hotspot.
pub(crate) fn dressing_art() -> GameArt {
    let mut art = art();
    let native = GameFrame {
        stream: 0,
        anchor: [4.0, 24.0],
        ..frame(640)
    };
    art.scenery.shrubs = vec![native; 6];
    art.scenery.snags = vec![native; 1];
    art.scenery.stumps = vec![native; 3];
    art.scenery.logs = vec![native; 2];
    art
}
pub(crate) fn dressing(kind: u8) -> SceneResource {
    SceneResource {
        kind,
        ..resource(0, 0)
    }
}

/// Native sixteen-direction actor rows for fixtures that supply unit pixels.
pub(crate) fn unit_rows(art: &mut GameArt) {
    art.actors = vec![Vec::new(); 167];
    art.actors[70] = vec![art.standing[0]; 16];
    art.actors[71] = vec![art.walking[0]; 16];
}
