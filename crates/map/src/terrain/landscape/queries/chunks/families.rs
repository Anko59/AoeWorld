//! Source-backed tree species.
//!
//! Applied only to trees already selected by the coherent density descriptor.
//! It does not alter density, terrain, resources, reservations, IDs,
//! positions, amounts or variants.
use super::{Biome, ResourceVisualFamily, TileCoord, unsigned_noise};
use crate::GroundMaterial;
use ResourceVisualFamily as F;

/// Modeled stand edge, in world tiles; not a measured canopy size.
const MIXED_STAND_TILES: i32 = 16;

/// Above this height broadleaf stands give way to conifers (subalpine band).
const TREELINE_CONIFER_CENTIMETERS: i32 = 180_000;

/// Where a tree grows: the coarse biome, the composed ground and its height.
#[derive(Clone, Copy, Debug)]
pub(super) struct TreeSite {
    pub biome: Biome,
    pub material: GroundMaterial,
    pub height_centimeters: i32,
}

/// Locked PNV v0.2 classes retain distinctions lost by the coarse biome.
/// Legend: Zenodo record 3526620, pnv_biome.type_biome00k_c_250m_s0..0cm_
/// 2000..2017_v0.2.tif.csv, SHA256
/// bd95b5d365c2b1abc2a4797e365e61a6fe3f7814a64596cc2ee734cc35fc1eae.
/// Each class names a weighted species mix (DE forest pairings: Mediterranean
/// cypress/olive/stone pine, savanna acacia/baobab, jungle/bamboo/palm...).
/// One species fills each modeled 16×16 WORLD-TILE stand; this is a visual
/// model, NOT measured canopy size or botanical proportion. Euclidean blocks
/// preserve spatial correlation across signed coordinates. Missing classes use
/// the biome mix. Snow ground draws snowy species; high ground draws conifers.
pub(super) fn source_tree_family(
    mut geography_key: [u8; 32],
    procedural_seed: u64,
    source_class: Option<u8>,
    site: TreeSite,
    position: TileCoord,
) -> ResourceVisualFamily {
    let mix: &[(ResourceVisualFamily, u8)] = match source_class {
        Some(1 | 2) => &[(F::Jungle, 5), (F::Tropical, 3), (F::Bamboo, 2)],
        Some(3) => &[(F::Jungle, 4), (F::Bamboo, 3), (F::Tropical, 3)],
        Some(4 | 16) => &[(F::Olive, 4), (F::Cypress, 3), (F::ItalianPine, 3)],
        Some(7) => &[(F::GreenOak, 5), (F::Spruce, 5)],
        Some(8 | 15) => &[(F::Conifer, 5), (F::Spruce, 5)],
        Some(9) => &[(F::Broadleaf, 4), (F::Conifer, 4), (F::Birch, 2)],
        Some(13) => &[(F::Broadleaf, 5), (F::GreenOak, 3), (F::AutumnOak, 2)],
        Some(14) => &[(F::Birch, 6), (F::Conifer, 4)],
        Some(17) => &[(F::Conifer, 6), (F::ItalianPine, 4)],
        Some(18 | 19) => &[(F::Acacia, 7), (F::Baobab, 1), (F::DryScrub, 2)],
        Some(20 | 22) => &[(F::Acacia, 4), (F::DryScrub, 4), (F::DeadTree, 2)],
        Some(27) => &[(F::Tropical, 6), (F::DeadTree, 2), (F::Dragon, 2)],
        Some(28..=32) => &[(F::Conifer, 4), (F::Birch, 4), (F::DeadTree, 2)],
        _ => biome_mix(site.biome),
    };
    for (key_byte, seed_byte) in geography_key.iter_mut().zip(procedural_seed.to_le_bytes()) {
        *key_byte ^= seed_byte;
    }
    let family = if mix.len() == 1 {
        mix[0].0
    } else {
        let value = unsigned_noise(
            geography_key,
            b"pnv-mixed-stand",
            position.x.div_euclid(MIXED_STAND_TILES),
            position.y.div_euclid(MIXED_STAND_TILES),
        );
        weighted(mix, value)
    };
    let family = if site.height_centimeters > TREELINE_CONIFER_CENTIMETERS {
        match family {
            F::Broadleaf | F::GreenOak | F::AutumnOak | F::Birch => F::Spruce,
            other => other,
        }
    } else {
        family
    };
    if matches!(site.material, GroundMaterial::Snow | GroundMaterial::Ice) {
        snowy(family)
    } else {
        family
    }
}

fn weighted(mix: &[(ResourceVisualFamily, u8)], value: u64) -> ResourceVisualFamily {
    let total: u64 = mix.iter().map(|&(_, weight)| u64::from(weight)).sum();
    let mut roll = value % total.max(1);
    for &(family, weight) in mix {
        if roll < u64::from(weight) {
            return family;
        }
        roll -= u64::from(weight);
    }
    mix[0].0
}

fn biome_mix(biome: Biome) -> &'static [(ResourceVisualFamily, u8)] {
    match biome {
        Biome::Temperate => &[(F::Broadleaf, 6), (F::GreenOak, 4)],
        Biome::Boreal => &[(F::Conifer, 5), (F::Spruce, 5)],
        Biome::Tropical => &[(F::Tropical, 5), (F::Jungle, 5)],
        Biome::Woodland => &[(F::Olive, 4), (F::Cypress, 3), (F::ItalianPine, 3)],
        Biome::Savanna => &[(F::Acacia, 8), (F::DryScrub, 2)],
        Biome::Steppe => &[(F::DryScrub, 6), (F::Acacia, 4)],
        Biome::Desert => &[(F::Tropical, 7), (F::DeadTree, 3)],
        Biome::Tundra => &[(F::Conifer, 6), (F::DeadTree, 4)],
        Biome::Alpine => &[(F::Spruce, 6), (F::Conifer, 4)],
        Biome::Polar => &[(F::DeadTree, 1)],
    }
}

/// Snow-covered art of the same silhouette where DE has one.
fn snowy(family: ResourceVisualFamily) -> ResourceVisualFamily {
    match family {
        F::Conifer | F::ItalianPine => F::SnowPine,
        F::Spruce => F::SnowSpruce,
        F::Broadleaf | F::GreenOak | F::AutumnOak | F::Birch | F::Olive | F::Cypress => F::SnowOak,
        F::Acacia | F::Baobab | F::DryScrub | F::Dragon => F::DeadTree,
        other => other,
    }
}

#[path = "families/tests.rs"]
#[cfg(test)]
mod tests;
