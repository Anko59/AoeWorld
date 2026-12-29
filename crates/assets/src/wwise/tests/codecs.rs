use super::*;
use crate::wwise::{
    bits::{Reader, Writer},
    ogg, vorbis,
};

#[test]
fn pages_follow_the_ogg_standard() {
    let long = vec![5; 255 * 255 + 10];
    let bytes = ogg::pages(&[b"head".to_vec()], &[(long.clone(), 960)], 9);
    assert_eq!(bytes[..14], *b"OggS\0\x02\0\0\0\0\0\0\0\0");
    assert_eq!(bytes[14..22], [9, 0, 0, 0, 0, 0, 0, 0]);
    // Computed separately, by an implementation whose files libsndfile reads.
    assert_eq!(bytes[22..26], 0x710f_a717_u32.to_le_bytes());
    assert_eq!(bytes[26..32], *b"\x01\x04head");
    let second = &bytes[32..];
    assert_eq!((second[5], second[26]), (0, 255), "not yet the end");
    assert_eq!(second[6..14], [255; 8], "no packet ends on this page");
    let third = &second[27 + 255 + 255 * 255..];
    assert_eq!(third[5], 1 | 4, "goes on and ends the stream");
    assert_eq!(third[6..14], 960_u64.to_le_bytes());
    assert_eq!(third[26..28], [1, 10]);
}

/// The shortest setup that names real codebooks: one floor, residue, mapping, two modes.
fn short_setup() -> Vec<u8> {
    let mut to = Writer::default();
    for (value, bits) in [
        (0, 8), // one codebook
        (38, 10),
        (0, 6), // one floor with one partition
        (1, 5),
        (0, 4),
        (0, 3),
        (0, 2),
        (0, 8),
        (0, 2),
        (4, 4),
        (9, 4),
        (0, 6), // one residue without stages
        (1, 2),
        (0, 24),
        (64, 24),
        (7, 24),
        (0, 6),
        (0, 8),
        (0, 3),
        (0, 1),
        (0, 6), // one mapping
        (0, 1),
        (0, 1),
        (0, 2),
        (0, 24),
        (1, 6), // a short and a long mode
        (0, 1),
        (0, 8),
        (1, 1),
        (0, 8),
    ] {
        to.put(value, bits);
    }
    to.into_bytes()
}

#[test]
fn a_shortened_setup_gets_its_books_and_types_back() {
    let setup = vorbis::setup(&short_setup(), 1).unwrap();
    assert_eq!(setup.header[..7], *b"\x05vorbis");
    let mut from = Reader::new(&setup.header[7..]);
    assert_eq!(from.take(8).unwrap(), 0);
    assert_eq!(from.take(24).unwrap(), 0x56_4342, "a codebook begins");
    // The header ends with the framing bit behind two whole modes.
    let bits = (setup.header.len() - 7) * 8;
    let mut tail = Reader::new(&setup.header[7..]);
    let mut ones = Vec::new();
    for at in 0..bits {
        if tail.take(1).unwrap() == 1 {
            ones.push(at);
        }
    }
    let framing = *ones.last().unwrap();
    assert_eq!(ones[ones.len() - 2], framing - 41, "the long mode's flag");
    assert!(vorbis::setup(&short_setup()[..9], 1).is_err());
    let mut unknown = short_setup();
    unknown[1] = 255;
    unknown[2] |= 3;
    assert!(vorbis::setup(&unknown, 1).is_err());
}

#[test]
fn packets_learn_the_windows_of_their_neighbours() {
    let setup = vorbis::setup(&short_setup(), 1).unwrap();
    // The lowest bit is the mode: short, long, long, short.
    let packets: [&[u8]; 4] = [&[0b110], &[0b111], &[0b101], &[0b100]];
    let full = setup.packets(&packets).unwrap();
    let head = |n: usize| {
        let mut from = Reader::new(&full[n].0);
        let mut bit = || from.take(1).unwrap();
        (bit(), bit(), bit(), bit())
    };
    assert_eq!(head(0), (0, 0, 1, 1), "type, mode, then the packet itself");
    assert_eq!(
        head(1),
        (0, 1, 0, 1),
        "behind a short one, before a long one"
    );
    assert_eq!(head(2), (0, 1, 1, 0));
    assert_eq!(
        full.iter().map(|p| p.1).collect::<Vec<_>>(),
        [false, true, true, false]
    );
}

fn opus(sizes: &[u16], data: &[u8]) -> Vec<u8> {
    let mut format = vec![0x41, 0x30, 1, 0];
    format.extend(words(&[48_000]));
    format.resize(24, 0);
    format.extend(words(&[2000, 0]));
    format.extend([0x38, 1, 0, 0]);
    let seek: Vec<_> = sizes.iter().flat_map(|n| n.to_le_bytes()).collect();
    riff(&format, data, &seek)
}

#[test]
fn opus_packets_keep_their_bytes_and_get_their_time() {
    // One packet of 20 ms, one of two such frames.
    let clip = convert(&opus(&[2, 3], &[0x78, 1, 0x79, 2, 3]), 4).unwrap();
    assert_eq!(clip.extension, "ogg");
    assert!((clip.seconds - 2000.0 / 48_000.0).abs() < 1e-9);
    let head = clip
        .bytes
        .windows(8)
        .position(|w| w == b"OpusHead")
        .unwrap();
    assert_eq!(clip.bytes[head + 8..head + 12], [1, 1, 0x38, 1]);
    let ends: Vec<_> = (0..clip.bytes.len() - 14)
        .filter(|&at| clip.bytes[at..].starts_with(b"OggS"))
        .map(|at| u64::from_le_bytes(clip.bytes[at + 6..at + 14].try_into().unwrap()))
        .collect();
    assert_eq!(ends, [0, 0, 960, 2312], "the last is cut to the length");
    assert!(convert(&opus(&[2, 2], &[0x78, 1, 0x79, 2, 3]), 4).is_err());
    assert!(convert(&opus(&[9], &[0x78, 1]), 4).is_err());
}

#[test]
fn pcm_becomes_a_plain_wave_and_other_codecs_are_refused() {
    let clip = convert(&pcm(2, 100), 1).unwrap();
    assert_eq!((clip.extension, clip.bytes.len()), ("wav", 44 + 400));
    assert!((clip.seconds - 0.0125).abs() < 1e-9);
    let mut other = pcm(1, 10);
    other[20] = 2;
    assert!(convert(&other, 1).is_err());
    let cut = pcm(1, 10);
    for len in 0..cut.len() {
        assert!(convert(&cut[..len], 1).is_err());
    }
}
