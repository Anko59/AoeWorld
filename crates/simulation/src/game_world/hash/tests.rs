use super::super::{HitRecord, combat};
use super::*;
use aoe_core::{EntityId, PlayerId, Tick, TileCoord, WorldConfig, WorldPosition};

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

#[test]
fn one_unit_block_takes_few_writes_and_preserves_every_checkpoint() {
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(25, 25)).unwrap();
    let id = w.spawn_villager(PlayerId(0), at).unwrap();
    let unit = &w.units[w.lookup[&id]];
    let mut normal = blake3::Hasher::new();
    let mut checked = blake3::Hasher::new();
    let mut batch = Stream::new(&mut normal);
    let mut checkpoints = Stream::new(&mut checked);
    for _ in 0..UNIT_BLOCK {
        w.hash_unit_with_checkpoints(&mut batch, unit, |_, _| {});
        w.hash_unit_with_checkpoints(&mut checkpoints, unit, |_, hash| {
            hash.flush();
        });
    }
    assert_eq!(batch.flush().finalize(), checkpoints.flush().finalize());
    assert!(checkpoints.batches >= 6 * UNIT_BLOCK);
    assert!(
        (2..=16).contains(&batch.batches),
        "{} batches",
        batch.batches
    );
}
