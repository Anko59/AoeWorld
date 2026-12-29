use super::super::{HitRecord, combat};
use super::*;
use aoe_core::{EntityId, Tick};

#[test]
fn short_writes_and_direct_encoders_match_the_canonical_byte_stream() {
    let mut digest = blake3::Hasher::new();
    let mut reference = blake3::Hasher::new();
    {
        let mut stream = Stream::new(&mut digest);
        for size in [0, 1, 4, 8, 31, 16_384, 16_385, 32_769, 7] {
            let bytes = vec![size as u8; size];
            stream.update(&bytes);
            reference.update(&bytes);
            let hit = (size % 2 == 0).then_some(HitRecord {
                attacker: EntityId(3),
                tick: Tick(size as u64),
            });
            stream.hit(hit);
            combat::hash_hit(&mut reference, hit);
            assert_eq!(stream.flush().finalize(), reference.finalize());
        }
        stream.update(b"last field");
        reference.update(b"last field");
    }
    assert_eq!(digest.finalize(), reference.finalize());
}
