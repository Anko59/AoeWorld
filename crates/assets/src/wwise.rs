//! The installed DE sounds: packages, banks and recordings, for private play only.
//! Nothing is decoded: the original packets move into a wrapper the browser plays.
mod bank;
mod bits;
pub mod catalogue;
mod events;
pub mod names;
mod ogg;
mod opus;
mod package;
#[cfg(test)]
mod tests;
mod vorbis;

pub use bank::Library;
pub use events::{Graph, Recording};
pub use package::Package;

use crate::{Error, invalid, slice};

const FORMAT: &str = "Wwise";

/// The number Wwise gives a name: 32-bit FNV-1 of its lower-case form.
#[must_use]
pub fn number(name: &str) -> u32 {
    name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        hash.wrapping_mul(0x0100_0193) ^ u32::from(byte.to_ascii_lowercase())
    })
}

fn array<const N: usize>(bytes: &[u8], at: usize) -> Result<[u8; N], Error> {
    let mut out = [0; N];
    out.copy_from_slice(slice(bytes, at, N, FORMAT)?);
    Ok(out)
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, Error> {
    Ok(u16::from_le_bytes(array(bytes, at)?))
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, Error> {
    Ok(u32::from_le_bytes(array(bytes, at)?))
}

fn fail(at: usize, detail: impl Into<String>) -> Error {
    invalid(FORMAT, at, detail)
}

/// A recording ready for the browser.
pub struct Clip {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
    pub seconds: f64,
}

struct Wave<'a> {
    format: &'a [u8],
    data: &'a [u8],
    seek: &'a [u8],
}

fn wave(bytes: &[u8]) -> Result<Wave<'_>, Error> {
    if slice(bytes, 0, 4, FORMAT)? != b"RIFF" || slice(bytes, 8, 4, FORMAT)? != b"WAVE" {
        return Err(fail(0, "a recording is not a RIFF wave"));
    }
    let (mut format, mut data, mut seek) = (None, None, &[][..]);
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let len = u32_at(bytes, at + 4)? as usize;
        let body = slice(bytes, at + 8, len, FORMAT)?;
        match &array::<4>(bytes, at)? {
            b"fmt " => format = Some(body),
            b"data" => data = Some(body),
            b"seek" => seek = body,
            _ => {}
        }
        at += 8 + len;
    }
    Ok(Wave {
        format: format.ok_or_else(|| fail(12, "a recording has no format"))?,
        data: data.ok_or_else(|| fail(12, "a recording has no data"))?,
        seek,
    })
}

/// Give one installed recording a standard wrapper, its packets unchanged.
pub fn convert(bytes: &[u8], serial: u32) -> Result<Clip, Error> {
    let wave = wave(bytes)?;
    let channels = u16_at(wave.format, 2)?;
    let rate = u32_at(wave.format, 4)?;
    if !(1..=2).contains(&channels) || !(8_000..=48_000).contains(&rate) {
        return Err(fail(0, format!("{channels} channels at {rate} Hz")));
    }
    match u16_at(wave.format, 0)? {
        0xffff => vorbis::convert(&wave, channels, rate, serial),
        0x3041 => opus::convert(&wave, channels, serial),
        0xfffe => pcm(&wave, channels, rate),
        codec => Err(fail(0, format!("codec {codec:#06x} is not supported"))),
    }
}

fn pcm(wave: &Wave<'_>, channels: u16, rate: u32) -> Result<Clip, Error> {
    let frame = channels * 2;
    if u16_at(wave.format, 14)? != 16 || !wave.data.len().is_multiple_of(usize::from(frame)) {
        return Err(fail(0, "only whole 16-bit PCM frames are supported"));
    }
    let len = u32::try_from(wave.data.len()).map_err(|_| fail(0, "PCM length"))?;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((len + 36).to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    bytes.extend(channels.to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * u32::from(frame)).to_le_bytes());
    bytes.extend(frame.to_le_bytes());
    bytes.extend(b"\x10\0data");
    bytes.extend(len.to_le_bytes());
    bytes.extend(wave.data);
    Ok(Clip {
        bytes,
        extension: "wav",
        seconds: f64::from(len / u32::from(frame)) / f64::from(rate),
    })
}
