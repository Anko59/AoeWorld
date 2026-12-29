//! Wraps the synthetic numeric records in the real sequential DAT layout, so the
//! research table is read the way the installed file is: by table position.
//!
//! The loose records fill the terrain-restriction table, which readers skip as raw
//! bytes and the marker scanners still find. A valid environment, an empty roster
//! and a small research table follow.

const RESTRICTIONS: usize = 512;

fn name(b: &mut Vec<u8>, text: &str) {
    b.extend([0x60, 0x0a]);
    b.extend((text.len() as u16).to_le_bytes());
    b.extend(text.as_bytes());
}

fn zeros(b: &mut Vec<u8>, n: usize) {
    b.resize(b.len() + n, 0);
}

/// One research per `icons` entry, whose index is its gameplay ID.
pub(super) fn wrap(records: &[u8], icons: &[i16]) -> Vec<u8> {
    let columns = records
        .len()
        .div_ceil(RESTRICTIONS)
        .saturating_sub(8)
        .div_ceil(20);
    let mut b = b"VER 8.9\0".to_vec();
    b.extend((RESTRICTIONS as u16).to_le_bytes());
    b.extend((columns as u16).to_le_bytes());
    b.extend(records);
    b.resize(8 + 4 + RESTRICTIONS * (8 + columns * 20), 0);
    zeros(&mut b, 6); // colours, sounds and graphic slots, all empty
    zeros(&mut b, 24 + 19 * 6 + 2);
    for _ in 0..200 {
        zeros(&mut b, 8);
        name(&mut b, "");
        name(&mut b, "");
        zeros(&mut b, 28);
        name(&mut b, "");
        zeros(&mut b, 30 + 19 * 6 + 6 + 30 * 7 + 4);
    }
    zeros(&mut b, 63 + 8); // random maps and their runtime pointer
    zeros(&mut b, 4 + 4); // no effects, no shared unit headers
    b.extend(1_u16.to_le_bytes());
    b.push(0);
    name(&mut b, "Neutral");
    b.extend(0_u16.to_le_bytes());
    b.extend((-1_i16).to_le_bytes());
    b.extend((-1_i16).to_le_bytes());
    zeros(&mut b, 1 + 2); // icon set, no unit slots
    b.extend((icons.len() as u16).to_le_bytes());
    for &icon in icons {
        b.extend([0xff; 12]); // no prerequisites
        zeros(&mut b, 15 + 2); // costs and required count
        b.extend((-1_i16).to_le_bytes()); // civilisation
        zeros(&mut b, 2 + 8); // full-tech mode and language strings
        b.extend((-1_i16).to_le_bytes()); // effect
        zeros(&mut b, 2);
        b.extend(icon.to_le_bytes());
        zeros(&mut b, 8);
        name(&mut b, "TEST");
        b.push(0);
        b.extend(1_u16.to_le_bytes());
        b.extend(1_i16.to_le_bytes()); // researched at building 1
        zeros(&mut b, 2 + 1 + 4);
    }
    zeros(&mut b, 28 + 1 + 1 + 2 + 1 + 4); // empty connections graph
    b
}
