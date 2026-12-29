//! Everything here is made up by the tests: no byte comes from a game.
mod codecs;
mod mix;

use super::*;
use std::io::Cursor;

pub(super) fn chunk(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = name.to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

pub(super) fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// A package with one bank and the given loose recordings.
pub(super) fn package(bank: &[u8], media: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let start = 28 + 4 + 20 + 4 + 20 * media.len();
    let mut out = b"AKPK".to_vec();
    let sizes = [0, 1, 0, 24, 4 + 20 * media.len() as u32, 0];
    out.extend(words(&sizes));
    out.extend(words(&[1, 900, 1, bank.len() as u32, start as u32, 0]));
    out.extend(words(&[media.len() as u32]));
    let mut at = start + bank.len();
    for (id, bytes) in media {
        out.extend(words(&[*id, 1, bytes.len() as u32, at as u32, 0]));
        at += bytes.len();
    }
    out.extend(bank);
    for (_, bytes) in media {
        out.extend(bytes);
    }
    out
}

/// A silent 16-bit PCM recording as the tool writes it.
pub(super) fn pcm(channels: u16, samples: usize) -> Vec<u8> {
    let mut format = [0xfffe_u16, channels]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect::<Vec<_>>();
    format.extend(words(&[8000, 0]));
    format.extend([0, 0, 16, 0]);
    format.extend([0; 8]);
    riff(&format, &vec![0; samples * 2 * usize::from(channels)], &[])
}

pub(super) fn riff(format: &[u8], data: &[u8], seek: &[u8]) -> Vec<u8> {
    let mut body = b"WAVE".to_vec();
    body.extend(chunk(b"fmt ", format));
    if !seek.is_empty() {
        body.extend(chunk(b"seek", seek));
    }
    body.extend(chunk(b"data", data));
    chunk(b"RIFF", &body)
}

#[test]
fn names_become_numbers_whatever_their_case() {
    assert_eq!(number(""), 0x811c_9dc5);
    assert_eq!(number("a"), 0x050c_5d7e);
    assert_eq!(number("Some_Name"), number("some_name"));
}

#[test]
fn the_longest_copy_of_a_recording_wins() {
    let whole = pcm(1, 40);
    let mut index = words(&[7, 0, 60]);
    index.extend(words(&[8, 60, 10]));
    let mut bank = chunk(b"DIDX", &index);
    bank.extend(chunk(
        b"DATA",
        &[whole[..60].to_vec(), vec![1; 10]].concat(),
    ));
    let input = Cursor::new(package(&bank, &[(7, whole.clone())]));
    let (mut library, _) = Library::open([input], "").unwrap();
    assert_eq!(library.recording(7).unwrap(), Some(whole));
    assert_eq!(library.recording(8).unwrap(), Some(vec![1; 10]));
    assert_eq!(library.recording(9).unwrap(), None);
}

#[test]
fn damaged_packages_are_refused() {
    let mut bank = chunk(b"DIDX", &words(&[7, 0, 4]));
    bank.extend(chunk(b"DATA", &[0; 4]));
    let good = package(&bank, &[(3, vec![0; 9])]);
    assert!(Library::open([Cursor::new(good.clone())], "").is_ok());
    for len in 0..good.len() {
        assert!(Library::open([Cursor::new(good[..len].to_vec())], "").is_err());
    }
    let mut outside = chunk(b"DIDX", &words(&[7, 2, 4]));
    outside.extend(chunk(b"DATA", &[0; 4]));
    assert!(Library::open([Cursor::new(package(&outside, &[]))], "").is_err());
}
