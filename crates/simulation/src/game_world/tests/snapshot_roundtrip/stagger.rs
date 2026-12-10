//! A loaded save builds each player's Steward zones on that player's own
//! second, and a Steward does not act before its zone exists.
use super::*;

#[test]
fn restored_steward_zones_wait_for_their_players_second() {
    let (mut saved, start) = flat();
    let player = PlayerId(0);
    saved.initialize_village(player, start).unwrap();
    let at = saved.units().next().unwrap().position;
    let steward = saved
        .spawn_kind(player, crate::UnitKind::Steward, at)
        .unwrap();
    let center = saved.buildings().next().unwrap().id;
    saved.issue_garrison(player, steward, center).unwrap();
    for _ in 0..40 {
        saved.advance();
    }
    let (mut restored, _) = roundtrip(&saved, flat().0);
    let hz = u64::from(restored.config.tick_hz);
    let (mut built, mut seen) = (None, false);
    for _ in 0..(12 * hz) {
        restored.advance();
        let waiting = restored.steward_zone_pending(player);
        seen |= waiting;
        if seen && built.is_none() && !waiting {
            built = Some(restored.tick.0);
        }
    }
    let built = built.expect("the zone is built within the stagger");
    assert_eq!((built / hz) % 8, 0, "player 0 looks on its own second");
}
