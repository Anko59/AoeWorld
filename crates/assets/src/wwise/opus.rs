//! Wwise Opus: plain packets, their sizes listed in a table of their own.
use super::{Clip, Error, FORMAT, Wave, fail, ogg, slice, u16_at, u32_at};

/// Samples of one packet at 48 kHz, from its first bytes (RFC 6716, section 3.1).
fn samples(packet: &[u8]) -> Option<u64> {
    let first = *packet.first()?;
    let frame = match first >> 3 {
        config @ 0..12 => [480, 960, 1920, 2880][usize::from(config & 3)],
        config @ 12..16 => [480, 960][usize::from(config & 1)],
        config => [120, 240, 480, 960][usize::from(config & 3)],
    };
    let count = match first & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => u64::from(packet.get(1)? & 63),
    };
    Some(frame * count).filter(|n| (1..=5760).contains(n))
}

pub(super) fn convert(wave: &Wave<'_>, channels: u16, serial: u32) -> Result<Clip, Error> {
    let total = u64::from(u32_at(wave.format, 24)?);
    let skip = u16_at(wave.format, 32)?;
    let mut head = b"OpusHead\x01".to_vec();
    head.push(channels as u8);
    head.extend(skip.to_le_bytes());
    head.extend(48_000_u32.to_le_bytes());
    head.extend([0; 3]);
    let mut tags = b"OpusTags".to_vec();
    tags.extend([0; 8]);
    let (mut at, mut played, mut packets) = (0, 0, Vec::new());
    for size in wave.seek.as_chunks::<2>().0 {
        let size = usize::from(u16::from_le_bytes(*size));
        let packet = slice(wave.data, at, size, FORMAT)?;
        played += samples(packet).ok_or_else(|| fail(at, "invalid Opus packet"))?;
        packets.push((packet.to_vec(), played.min(total + u64::from(skip))));
        at += size;
    }
    if packets.is_empty() || at != wave.data.len() {
        return Err(fail(at, "the Opus size table does not match the data"));
    }
    Ok(Clip {
        bytes: ogg::pages(&[head, tags], &packets, serial),
        extension: "ogg",
        seconds: total as f64 / 48_000.0,
    })
}
