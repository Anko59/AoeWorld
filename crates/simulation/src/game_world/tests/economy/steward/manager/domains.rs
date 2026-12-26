use super::*;

#[test]
fn overlapping_domains_read_each_covered_chunk_once() {
    let r = crate::STEWARD_RULES.radius_tiles;
    let size = SPATIAL_CHUNK_TILES;
    let mut seats = Vec::new();
    let mut expected = BTreeSet::new();
    for (x, y) in [
        (100, 100),
        (0, 0),
        (100, 100),
        (99, 32),
        (127, 239),
        (100, 900),
        (700, 500),
        (64, 31),
    ] {
        seats.push(Seat {
            player: PlayerId(1),
            at: TileCoord::new(x, y),
            shelter: EntityId(1),
        });
        for x in (x - r).max(0) / size..=(x + r) / size {
            for y in (y - r).max(0) / size..=(y + r) / size {
                expected.insert(ChunkCoord { x, y });
            }
        }
        let got: Vec<_> = domain_chunks(&seats).collect();
        assert_eq!(got.len(), expected.len());
        assert_eq!(got.iter().copied().collect::<BTreeSet<_>>(), expected);
        seats.reverse();
        assert_eq!(domain_chunks(&seats).collect::<Vec<_>>(), got);
    }
}
