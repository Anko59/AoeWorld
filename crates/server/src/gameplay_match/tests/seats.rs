use super::super::seats::{FarWalk, match_ideals};
use aoe_core::TileCoord;
#[test]
fn walk_is_bounded_without_land() {
    let mut walk = FarWalk::new(TileCoord::new(50, 50), 200);
    assert_eq!(walk.next(&mut |_| true, &mut |_| true), None);
    assert!(walk.examined < 20_000, "examined {}", walk.examined);
}

#[test]
fn a_seed_decides_who_starts_where() {
    let canonical = match_ideals(16_000, 100, None);
    let layout = |seed| match_ideals(16_000, 100, Some(seed));
    assert_eq!(layout(7), layout(7), "the same seed gives the same layout");
    assert_eq!(layout(7).len(), 100);
    let humans: std::collections::BTreeSet<_> = (1..=30).map(|seed| layout(seed)[0]).collect();
    assert!(
        humans.len() >= 25,
        "slot 0 started in {} places",
        humans.len()
    );
    assert_ne!(layout(1), canonical);
    // Fair: a shuffle only moves who sits where, and each cell keeps its
    // own neighbourhood (no two ideals closer than half a cell).
    let cell = (16_000 - 2 * 1_600) / 10;
    for seed in [1, 2, 3] {
        let ideals = layout(seed);
        for (at, a) in ideals.iter().enumerate() {
            for b in &ideals[at + 1..] {
                assert!((a.x - b.x).abs().max((a.y - b.y).abs()) >= cell / 2);
            }
        }
    }
    // The human (slot 0) takes a different canonical seat's cell across
    // seeds, not merely a differently nudged copy of the first cell (#2170):
    // nearest-canonical-cell coverage, so Tunis one match can be Sinai the
    // next, and the same seed repeats the same cell.
    let canonical = match_ideals(4_000, 12, None);
    let human_cell = |seed| {
        let human = match_ideals(4_000, 12, Some(seed))[0];
        canonical
            .iter()
            .enumerate()
            .min_by_key(|(_, cell)| (cell.x - human.x).abs().max((cell.y - human.y).abs()))
            .map(|(index, _)| index)
            .expect("canonical layout is non-empty")
    };
    let cells: std::collections::BTreeSet<_> = (1..=40).map(human_cell).collect();
    assert!(
        cells.len() >= 8,
        "slot 0 took only {} of 12 canonical cells across seeds",
        cells.len()
    );
    assert_eq!(human_cell(7), human_cell(7), "same seed, same human cell");
    // A small ring turns: two players do not always sit on the same diagonal.
    let rings: std::collections::BTreeSet<_> = (1..=20)
        .map(|seed| match_ideals(4_000, 2, Some(seed))[0])
        .collect();
    assert!(rings.len() >= 10);
}
