use super::*;
use crate::navigation::planner::records::{LocalTile, Records};

#[test]
fn ordinary_search_records_use_eight_bytes_per_entry() {
    assert_eq!(size_of::<(LocalTile, u32)>(), 8);
    let start = TileCoord::new(1_000_000, 600_000);
    let mut records = Records::new(start);
    let edge = SearchRecord::new((1 << 28) - 1, (1, -1));
    for (dx, dy) in [(-32_768, 32_767), (32_767, -32_768), (0, 0), (17, -23)] {
        let tile = TileCoord::new(start.x + dx, start.y + dy);
        records.insert(tile, edge);
        assert_eq!(records.get(&tile), Some(edge));
    }
    assert_eq!(records.len(), 4);
    assert_eq!(records.compact_len(), 4);
}

#[test]
fn search_records_keep_far_tiles_and_large_costs_exactly() {
    let start = TileCoord::new(80_000, 40_000);
    let nearby = TileCoord::new(80_002, 40_006);
    let far = TileCoord::new(80_002 + 65_536, 40_006);
    let mut records = Records::new(start);
    let expensive = SearchRecord::new(
        u64::from(MAX_ROUTE_PLANNER_WORK) * u64::from(u32::MAX),
        (0, -1),
    );
    let cheap = SearchRecord::new(16, (-1, 0));
    records.insert(nearby, expensive);
    records.insert(far, cheap);
    assert_eq!(records.compact_len(), 0);
    assert_eq!(records.get(&nearby), Some(expensive));
    assert_eq!(records.get(&far), Some(cheap));

    // An improved route can move a record from wide to compact storage.
    records.insert(nearby, cheap);
    assert_eq!(records.len(), 2);
    assert_eq!(records.compact_len(), 1);
    assert_eq!(records.get(&nearby), Some(cheap));
    assert_eq!(records.get(&far), Some(cheap));
    let entries = records.iter().collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(entries, [(nearby, cheap), (far, cheap)].into());
}
