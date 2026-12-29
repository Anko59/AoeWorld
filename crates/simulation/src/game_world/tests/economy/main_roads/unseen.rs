//! A road grows as fast where nobody looks.
use super::*;

/// Another player watches the road, or land far from it.
fn seen(w: &mut GameWorld, near: bool) {
    let observer = PlayerId(1);
    w.set_human_seats(&[observer]);
    let start = if near { 0 } else { 2_000 };
    w.set_human_views(&[crate::HumanView {
        player: observer,
        region: TileRect::from_xywh(start, start, 240, 240),
        unit_zoom: true,
    }]);
    assert_eq!(w.watched_tile(TileCoord::new(60, 62)), near);
}

/// Ticks a Steward's crew takes to join his town with one at `second`.
fn towns(near: bool, second: TileRect) -> u64 {
    let (mut w, first) = realm();
    town(&mut w, second);
    seat(&mut w, UnitKind::Steward, first);
    seen(&mut w, near);
    for tick in 1..20_000 {
        w.advance();
        if joined(&w, FIRST, second) {
            return tick;
        }
    }
    panic!("{second:?} not joined, {} tiles", roads(&w).len());
}

/// Which of the busy villagers is free first differs from run to run, so one
/// pair of towns says little: four pairs together.
#[test]
fn out_of_view_a_crew_joins_two_towns_as_fast() {
    let places = [(80, 70), (80, 60), (84, 52), (72, 84)];
    let all = |near| places.map(|(x, y)| towns(near, TileRect::from_xywh(x, y, 4, 4)));
    let (watched, unseen) = (all(true), all(false));
    let sum = |ticks: [u64; 4]| ticks.iter().sum::<u64>();
    eprintln!("PAIRS out of view {unseen:?}, in view {watched:?}");
    assert!(
        sum(unseen).abs_diff(sum(watched)) * 100 <= sum(watched) * 15,
        "out of view {unseen:?}, in view {watched:?}"
    );
}
