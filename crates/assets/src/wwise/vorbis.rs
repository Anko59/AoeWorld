//! Wwise Vorbis: the same packets as standard Vorbis with everything left out that a
//! decoder could look up. Codebooks are named by number; `books.hex` holds those the
//! game uses, taken from the libvorbis encoder (see `books.LICENSE`).
use super::{
    Clip, Error, FORMAT, Wave,
    bits::{Reader, Writer},
    fail, ogg, slice, u16_at, u32_at,
};
use std::{collections::HashMap, sync::OnceLock};

type Books = HashMap<u32, (u32, Vec<u8>)>;

fn books() -> Result<&'static Books, Error> {
    static BOOKS: OnceLock<Option<Books>> = OnceLock::new();
    BOOKS
        .get_or_init(|| read_books(include_str!("books.hex")).ok())
        .as_ref()
        .ok_or_else(|| fail(0, "invalid codebook table"))
}

/// Count, then for each book its number, its length in bits and its bytes.
fn read_books(text: &str) -> Result<Books, Error> {
    let digits: Vec<_> = text.chars().filter_map(|c| c.to_digit(16)).collect();
    let bytes: Vec<_> = (digits.as_chunks::<2>().0.iter())
        .map(|[high, low]| (high << 4 | low) as u8)
        .collect();
    let mut at = 2;
    (0..u16_at(&bytes, 0)?)
        .map(|_| {
            let id = u32::from(u16_at(&bytes, at)?);
            let bits = u32_at(&bytes, at + 2)?;
            let len = bits.div_ceil(8) as usize;
            let book = slice(&bytes, at + 6, len, FORMAT)?.to_vec();
            at += 6 + len;
            Ok((id, (bits, book)))
        })
        .collect()
}

pub(super) struct Setup {
    pub header: Vec<u8>,
    /// Which modes use the long window.
    long: Vec<bool>,
    mode_bits: u32,
}

fn bits_for(value: u32) -> u32 {
    u32::BITS - value.leading_zeros()
}

/// Restore a full setup header (Vorbis I, section 4.2.4) from the shortened one.
pub(super) fn setup(bytes: &[u8], channels: u16) -> Result<Setup, Error> {
    let known = books()?;
    let mut from = Reader::new(bytes);
    let mut to = Writer::default();
    let count = to.copy(&mut from, 8)? + 1;
    for _ in 0..count {
        let id = from.take(10)?;
        let (bits, book) = known
            .get(&id)
            .ok_or_else(|| fail(0, format!("codebook {id} is not known")))?;
        let mut book = Reader::new(book);
        for _ in 0..bits / 32 {
            to.copy(&mut book, 32)?;
        }
        to.copy(&mut book, bits % 32)?;
    }
    to.put(0, 6 + 16); // one unused time transform
    for _ in 0..=to.copy(&mut from, 6)? {
        floor(&mut from, &mut to)?;
    }
    for _ in 0..=to.copy(&mut from, 6)? {
        residue(&mut from, &mut to)?;
    }
    let channel_bits = bits_for(u32::from(channels) - 1);
    for _ in 0..=to.copy(&mut from, 6)? {
        to.put(0, 16);
        let submaps = if to.copy(&mut from, 1)? == 1 {
            to.copy(&mut from, 4)? + 1
        } else {
            1
        };
        if to.copy(&mut from, 1)? == 1 {
            for _ in 0..=to.copy(&mut from, 8)? {
                to.copy(&mut from, channel_bits)?;
                to.copy(&mut from, channel_bits)?;
            }
        }
        to.copy(&mut from, 2)?;
        if submaps > 1 {
            to.copy(&mut from, 4 * u32::from(channels))?;
        }
        for _ in 0..submaps {
            to.copy(&mut from, 24)?;
        }
    }
    let modes = to.copy(&mut from, 6)? + 1;
    let long = (0..modes)
        .map(|_| {
            let long = to.copy(&mut from, 1)? == 1;
            to.put(0, 32);
            to.copy(&mut from, 8)?;
            Ok(long)
        })
        .collect::<Result<_, Error>>()?;
    to.put(1, 1);
    if from.left() >= 8 {
        return Err(fail(0, "unread bytes behind the Vorbis setup"));
    }
    let mut header = b"\x05vorbis".to_vec();
    header.extend(to.into_bytes());
    Ok(Setup {
        header,
        long,
        mode_bits: bits_for(modes - 1),
    })
}

fn floor(from: &mut Reader<'_>, to: &mut Writer) -> Result<(), Error> {
    to.put(1, 16);
    let partitions = to.copy(from, 5)?;
    let classes = (0..partitions)
        .map(|_| to.copy(from, 4))
        .collect::<Result<Vec<_>, _>>()?;
    let mut sizes = Vec::new();
    for _ in 0..classes.iter().max().map_or(0, |max| max + 1) {
        sizes.push(to.copy(from, 3)? + 1);
        let subclasses = to.copy(from, 2)?;
        if subclasses > 0 {
            to.copy(from, 8)?;
        }
        for _ in 0..1 << subclasses {
            to.copy(from, 8)?;
        }
    }
    to.copy(from, 2)?;
    let range = to.copy(from, 4)?;
    for class in classes {
        for _ in 0..sizes[class as usize] {
            to.copy(from, range)?;
        }
    }
    Ok(())
}

fn residue(from: &mut Reader<'_>, to: &mut Writer) -> Result<(), Error> {
    let kind = from.take(2)?;
    to.put(kind, 16);
    for _ in 0..3 {
        to.copy(from, 24)?;
    }
    let classes = to.copy(from, 6)? + 1;
    to.copy(from, 8)?;
    let mut stages = 0;
    for _ in 0..classes {
        stages += to.copy(from, 3)?.count_ones();
        if to.copy(from, 1)? == 1 {
            stages += to.copy(from, 5)?.count_ones();
        }
    }
    for _ in 0..stages {
        to.copy(from, 8)?;
    }
    Ok(())
}

impl Setup {
    fn is_long(&self, packet: &[u8]) -> Result<bool, Error> {
        let mode = Reader::new(packet).take(self.mode_bits)?;
        (self.long.get(mode as usize).copied()).ok_or_else(|| fail(0, "unknown Vorbis mode"))
    }

    /// Put back the packet type and, for a long window, the shapes of its neighbours.
    pub(super) fn packets(&self, short: &[&[u8]]) -> Result<Vec<(Vec<u8>, bool)>, Error> {
        let long = short
            .iter()
            .map(|packet| self.is_long(packet))
            .collect::<Result<Vec<_>, _>>()?;
        (short.iter().enumerate())
            .map(|(index, packet)| {
                let mut from = Reader::new(packet);
                let mut to = Writer::default();
                to.put(0, 1);
                to.copy(&mut from, self.mode_bits)?;
                if long[index] {
                    let before = index > 0 && long[index - 1];
                    let after = long.get(index + 1).copied().unwrap_or(false);
                    to.put(u32::from(before), 1);
                    to.put(u32::from(after), 1);
                }
                to.rest(&mut from)?;
                Ok((to.into_bytes(), long[index]))
            })
            .collect()
    }
}

pub(super) fn convert(
    wave: &Wave<'_>,
    channels: u16,
    rate: u32,
    serial: u32,
) -> Result<Clip, Error> {
    let total = u64::from(u32_at(wave.format, 24)?);
    let [short, long] = super::array(wave.format, 64)?;
    if !(6..=13).contains(&short) || !(short..=13).contains(&long) {
        return Err(fail(64, "invalid Vorbis block sizes"));
    }
    // A seek table, the shortened setup, then every packet behind its length.
    let mut at = u32_at(wave.format, 40)? as usize;
    let mut next = || {
        let len = usize::from(u16_at(wave.data, at)?);
        let packet = slice(wave.data, at + 2, len, FORMAT)?;
        at += 2 + len;
        Ok::<_, Error>((packet, at < wave.data.len()))
    };
    let (setup_bytes, mut more) = next()?;
    let setup = setup(setup_bytes, channels)?;
    let mut packets = Vec::new();
    while more {
        let (packet, another) = next()?;
        packets.push(packet);
        more = another;
    }
    if packets.is_empty() {
        return Err(fail(0, "a recording without packets"));
    }
    let mut first = b"\x01vorbis\0\0\0\0".to_vec();
    first.push(channels as u8);
    first.extend(rate.to_le_bytes());
    first.extend([0; 12]);
    first.extend([short | long << 4, 1]);
    let mut comment = b"\x03vorbis".to_vec();
    comment.extend([0, 0, 0, 0, 0, 0, 0, 0, 1]);
    let (mut played, mut before) = (0, None);
    let packets: Vec<_> = (setup.packets(&packets)?.into_iter())
        .map(|(packet, is_long)| {
            let size = 1_u64 << if is_long { long } else { short };
            // Two windows overlap: a packet completes a quarter of each.
            played += before.map_or(0, |before: u64| (before + size) / 4);
            before = Some(size);
            (packet, played.min(total))
        })
        .collect();
    if played < total {
        return Err(fail(0, "a recording is shorter than it says"));
    }
    Ok(Clip {
        bytes: ogg::pages(&[first, comment, setup.header], &packets, serial),
        extension: "ogg",
        seconds: total as f64 / f64::from(rate),
    })
}
