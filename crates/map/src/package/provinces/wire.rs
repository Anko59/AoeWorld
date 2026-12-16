use super::*;
use std::io::{self, Read};

const MAGIC: &[u8; 8] = b"AOEPROV2";
const HEADER: usize = MAGIC.len() + 32 + 4 + 32 + 32;
pub const MAX_PROVINCE_ATLAS_BYTES: u64 = 512 << 20;
pub const MAX_PROVINCE_VIEW_BYTES: u64 = 24 << 20;

#[derive(Debug, thiserror::Error)]
#[error("invalid or oversized province layer")]
pub struct ProvinceFileError;

impl ProvinceAtlas {
    pub fn file_name(hash: &str) -> String {
        format!("pages/{hash}/provinces-v2.bin")
    }

    pub fn encode(&self, map: [u8; 32]) -> Result<Vec<u8>, ProvinceFileError> {
        if !self.valid() {
            return Err(ProvinceFileError);
        }
        let mut bytes = vec![0; HEADER];
        let mut view = serde_json::to_vec(&self.view()).map_err(|_| ProvinceFileError)?;
        let mut payload = postcard::to_allocvec(self).map_err(|_| ProvinceFileError)?;
        if view.len() as u64 > MAX_PROVINCE_VIEW_BYTES
            || payload.len() as u64 > MAX_PROVINCE_ATLAS_BYTES
        {
            return Err(ProvinceFileError);
        }
        bytes[..8].copy_from_slice(MAGIC);
        bytes[8..40].copy_from_slice(&map);
        bytes[40..44].copy_from_slice(&(view.len() as u32).to_le_bytes());
        bytes[44..76].copy_from_slice(blake3::hash(&view).as_bytes());
        bytes[76..HEADER].copy_from_slice(blake3::hash(&payload).as_bytes());
        bytes.append(&mut view);
        bytes.append(&mut payload);
        Ok(bytes)
    }

    /// The small client projection is independently checked. The server can
    /// fetch it without deserializing all of a large map's chunk runs.
    pub fn read_view(reader: impl Read, map: [u8; 32]) -> Result<Vec<u8>, ProvinceFileError> {
        read_view(reader, map).map(|(bytes, _)| bytes)
    }

    /// Verify the atlas in bounded scratch space during package registration.
    pub fn verify(mut reader: impl Read, map: [u8; 32]) -> Result<(), ProvinceFileError> {
        let (_, expected_atlas) = read_view(&mut reader, map)?;
        let mut hasher = blake3::Hasher::new();
        let bytes = io::copy(&mut reader.take(MAX_PROVINCE_ATLAS_BYTES + 1), &mut hasher)
            .map_err(|_| ProvinceFileError)?;
        if bytes == 0
            || bytes > MAX_PROVINCE_ATLAS_BYTES
            || hasher.finalize().as_bytes() != &expected_atlas
        {
            return Err(ProvinceFileError);
        }
        Ok(())
    }

    pub fn decode(mut bytes: &[u8], map: [u8; 32], side: i32) -> Result<Self, ProvinceFileError> {
        let (_, expected_atlas) = read_view(&mut bytes, map)?;
        if bytes.len() as u64 > MAX_PROVINCE_ATLAS_BYTES
            || blake3::hash(bytes).as_bytes() != &expected_atlas
        {
            return Err(ProvinceFileError);
        }
        let (atlas, remaining) =
            postcard::take_from_bytes::<Self>(bytes).map_err(|_| ProvinceFileError)?;
        if !remaining.is_empty() || atlas.side != side || !atlas.valid() {
            return Err(ProvinceFileError);
        }
        Ok(atlas)
    }

    fn valid(&self) -> bool {
        if self.side <= 0 || self.side as u64 > crate::request::MAX_TILES_PER_SIDE {
            return false;
        }
        let inside =
            |tile: TileCoord| (0..self.side).contains(&tile.x) && (0..self.side).contains(&tile.y);
        let chunks = (self.side + CHUNK_TILES - 1) / CHUNK_TILES;
        self.provinces
            .windows(2)
            .all(|pair| pair[0].id < pair[1].id)
            && self.provinces.iter().all(|province| {
                province.id > 0
                    && province.id <= self.side as u64 * self.side as u64
                    && (1..=MAX_AREA).contains(&province.area)
                    && inside(province.centre)
                    && inside(province.seat)
                    && province.harbour.is_none_or(inside)
                    && province.terrain.iter().map(|&v| u64::from(v)).sum::<u64>()
                        == u64::from(province.area)
                    && province
                        .runs
                        .iter()
                        .map(|run| u64::from(run.len))
                        .sum::<u64>()
                        == u64::from(province.area)
                    && province.runs.iter().all(|run| {
                        run.chunk < (chunks * chunks) as u32
                            && run.len > 0
                            && i32::from(run.start) + i32::from(run.len) <= CHUNK_AREA
                    })
                    && province.runs.windows(2).all(|pair| {
                        let [a, b] = [pair[0], pair[1]];
                        a.chunk < b.chunk || (a.chunk == b.chunk && a.start + a.len <= b.start)
                    })
            })
    }
}

fn read_view(
    mut reader: impl Read,
    map: [u8; 32],
) -> Result<(Vec<u8>, [u8; 32]), ProvinceFileError> {
    let mut header = [0; HEADER];
    reader
        .read_exact(&mut header)
        .map_err(|_| ProvinceFileError)?;
    if header[..8] != *MAGIC || header[8..40] != map {
        return Err(ProvinceFileError);
    }
    let size = u32::from_le_bytes(header[40..44].try_into().map_err(|_| ProvinceFileError)?);
    if size == 0 || u64::from(size) > MAX_PROVINCE_VIEW_BYTES {
        return Err(ProvinceFileError);
    }
    let mut view = vec![0; size as usize];
    reader
        .read_exact(&mut view)
        .map_err(|_| ProvinceFileError)?;
    if header[44..76] != *blake3::hash(&view).as_bytes() {
        return Err(ProvinceFileError);
    }
    let mut atlas_digest = [0; 32];
    atlas_digest.copy_from_slice(&header[76..HEADER]);
    Ok((view, atlas_digest))
}
