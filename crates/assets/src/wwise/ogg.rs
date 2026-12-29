//! Ogg pages around unchanged packets.

/// A packet and the count of samples complete once it has played.
pub(super) type Packet = (Vec<u8>, u64);

pub(super) fn pages(headers: &[Vec<u8>], packets: &[Packet], serial: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut sequence = 0;
    let all = headers.iter().map(|bytes| (bytes.as_slice(), 0));
    let all = all.chain(packets.iter().map(|(bytes, end)| (bytes.as_slice(), *end)));
    let total = headers.len() + packets.len();
    for (index, (bytes, end)) in all.enumerate() {
        let mut lacing = vec![255_u8; bytes.len() / 255];
        lacing.push((bytes.len() % 255) as u8);
        let mut rest = bytes;
        let last = lacing.len().div_ceil(255) - 1;
        for (part, segments) in lacing.chunks(255).enumerate() {
            let len = segments.iter().map(|&n| usize::from(n)).sum();
            let (body, after) = rest.split_at(len);
            rest = after;
            let flags = u8::from(part > 0)
                | u8::from(index == 0) << 1
                | u8::from(index + 1 == total && part == last) << 2;
            let start = out.len();
            out.extend(b"OggS\0");
            out.push(flags);
            out.extend(if part == last { end } else { u64::MAX }.to_le_bytes());
            out.extend(serial.to_le_bytes());
            out.extend(u32::to_le_bytes(sequence));
            out.extend([0; 4]);
            out.push(segments.len() as u8);
            out.extend(segments);
            out.extend(body);
            let sum = checksum(&out[start..]);
            out[start + 22..start + 26].copy_from_slice(&sum.to_le_bytes());
            sequence += 1;
        }
    }
    out
}

fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0, |sum, &byte| {
        (0..8).fold(sum ^ u32::from(byte) << 24, |sum, _| {
            sum << 1 ^ if sum >> 31 == 1 { 0x04c1_1db7 } else { 0 }
        })
    })
}
