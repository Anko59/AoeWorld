use super::*;
use crate::{
    DecorationFamily, HydrologyEvidenceMethod, HydrologyKind, HydrologyObservation, NativeExposure,
    NativeHeightBand,
};
mod helpers;
mod landscape;
use helpers::{bytes, decoration, fixture, malformed, tree};

const OBSERVATION: usize = HEADER_BYTES + TERRAIN_BYTES - 2;

#[test]
fn every_typed_field_round_trips_and_the_maximum_chunk_stays_bounded() {
    let mut chunk = fixture(8);
    let palettes = [
        EcologicalPalette::Temperate,
        EcologicalPalette::Boreal,
        EcologicalPalette::Tropical,
        EcologicalPalette::DryScrub,
        EcologicalPalette::Savanna,
        EcologicalPalette::Treeless,
    ];
    let exposures = [
        NativeExposure::Sheltered,
        NativeExposure::Open,
        NativeExposure::Exposed,
    ];
    let heights = [
        NativeHeightBand::Lowland,
        NativeHeightBand::Montane,
        NativeHeightBand::Subalpine,
        NativeHeightBand::Alpine,
        NativeHeightBand::Nival,
    ];
    for (index, tile) in chunk.tiles.iter_mut().enumerate() {
        let palette = palettes[index % palettes.len()];
        let strength = if matches!(
            palette,
            EcologicalPalette::Savanna | EcologicalPalette::Treeless
        ) {
            0
        } else {
            1000
        };
        tile.appearance = LandscapeAppearance {
            canopy_strength: strength,
            floor_strength: strength,
            palette,
            exposure: exposures[index % exposures.len()],
            height_band: heights[index % heights.len()],
        };
    }
    chunk.resources = [
        ResourceVisualFamily::Broadleaf,
        ResourceVisualFamily::Conifer,
        ResourceVisualFamily::DryScrub,
        ResourceVisualFamily::Tropical,
    ]
    .into_iter()
    .enumerate()
    .map(|(index, family)| tree(index, family))
    .collect();
    let mut gold = tree(4, ResourceVisualFamily::Generic);
    gold.node.kind = ResourceKind::Gold;
    gold.node.object = ObjectKind::GoldDeposit;
    chunk.resources.push(gold);
    chunk.decorations = [
        DecorationFamily::Shrub,
        DecorationFamily::Grass,
        DecorationFamily::Stone,
        DecorationFamily::Cliff,
    ]
    .into_iter()
    .enumerate()
    .map(|(index, family)| decoration(index, family))
    .collect();
    let encoded = CompactChunk::encode(&chunk).expect("encode");
    assert_eq!(encoded.decode().expect("decode"), chunk);
    assert_eq!(
        encoded.decoded_len().expect("size"),
        HEADER_BYTES + 8 * TILE_BYTES + 5 * RESOURCE_BYTES + 4 * DECORATION_BYTES
    );

    let mut maximum = fixture(MAX_CHUNK_TILES);
    maximum.resources = (0..MAX_CHUNK_TILES)
        .map(|index| tree(index, ResourceVisualFamily::Conifer))
        .collect();
    maximum.decorations = (0..MAX_CHUNK_TILES)
        .map(|index| decoration(index, DecorationFamily::Grass))
        .collect();
    let encoded = CompactChunk::encode(&maximum).expect("encode maximum");
    assert_eq!(encoded.decoded_len().expect("size"), 69_639);
    assert!(encoded.decoded_len().expect("size") < MAX_DECODED_CHUNK_BYTES);
    assert_eq!(encoded.decode().expect("maximum decode"), maximum);
}

#[test]
fn rejects_bad_header_counts_lengths_hex_and_oversized_payloads() {
    let valid = CompactChunk::encode(&fixture(1)).expect("fixture");
    let bytes = decode_hex(&valid.payload_hex).expect("hex");
    for length in 0..bytes.len() {
        assert!(malformed(&bytes[..length]).decode().is_err());
    }
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(
        malformed(&trailing).decode(),
        Err(CompactChunkError::InvalidLength)
    );
    for (offset, count, expected) in [
        (1, 1025_u16, CompactChunkError::TooManyTiles),
        (3, 2, CompactChunkError::TooManyResources),
        (5, 2, CompactChunkError::TooManyDecorations),
        (5, 1025, CompactChunkError::TooManyDecorations),
    ] {
        let mut bad = bytes.clone();
        bad[offset..offset + 2].copy_from_slice(&count.to_le_bytes());
        assert_eq!(malformed(&bad).decode(), Err(expected));
    }
    for payload_hex in ["0".to_owned(), "zz".to_owned()] {
        let bad = CompactChunk {
            payload_hex,
            ..valid.clone()
        };
        assert_eq!(bad.decode(), Err(CompactChunkError::InvalidHex));
    }
    let bad = CompactChunk {
        payload_hex: "00".repeat(MAX_DECODED_CHUNK_BYTES + 1),
        ..valid
    };
    assert_eq!(bad.decode(), Err(CompactChunkError::PayloadTooLarge));
}

#[test]
fn encoder_rejects_count_overflow() {
    let bad = fixture(MAX_CHUNK_TILES + 1);
    assert_eq!(
        CompactChunk::encode(&bad),
        Err(CompactChunkError::TooManyTiles)
    );
    let mut bad = fixture(0);
    bad.resources.push(tree(0, ResourceVisualFamily::Broadleaf));
    assert_eq!(
        CompactChunk::encode(&bad),
        Err(CompactChunkError::TooManyResources)
    );
    bad.resources.clear();
    bad.decorations.push(decoration(0, DecorationFamily::Grass));
    assert_eq!(
        CompactChunk::encode(&bad),
        Err(CompactChunkError::TooManyDecorations)
    );
}

#[test]
fn invalid_kind_method_pairs_reserved_bits_and_worldcover_codes_are_rejected() {
    let mut chunk = fixture(1);
    chunk.tiles[0].terrain.hydrology_observation = Some(HydrologyObservation {
        kind: HydrologyKind::Lake,
        method: HydrologyEvidenceMethod::HydroRiversBufferedCorridor,
    });
    assert_eq!(
        CompactChunk::encode(&chunk),
        Err(CompactChunkError::InvalidEnum)
    );
    let valid = bytes(&fixture(1));
    for (low, high) in [(13, 0), (0x10, 0), (0, 0x01), (0, 0xf0)] {
        let mut bad = valid.clone();
        bad[OBSERVATION] = low;
        bad[OBSERVATION + 1] = high;
        assert_eq!(
            malformed(&bad).decode(),
            Err(CompactChunkError::InvalidEnum)
        );
    }
    let mut bad = valid;
    bad[HEADER_BYTES + 17] |= 0x80;
    assert_eq!(
        malformed(&bad).decode(),
        Err(CompactChunkError::InvalidEnum)
    );
}

#[test]
fn five_bit_materials_round_trip_without_overlapping_any_biome() {
    let mut chunk = fixture(1);
    for material in 0..=16 {
        for climate in 0..=9 {
            chunk.tiles[0].terrain.material = ground_material(material).unwrap();
            chunk.tiles[0].terrain.biome = biome(climate).unwrap();
            let encoded = CompactChunk::encode(&chunk).expect("current material and biome");
            assert_eq!(encoded.decode().unwrap(), chunk);
        }
    }
}
