//! An army order names the units as the player selected them. In a 99-AI
//! match four whole probe groups (39 of 40 up to 399 of 400) stood idle all
//! run: one member had died before the order arrived, and the whole order was
//! refused as `UnknownEntity`. The fallen are left out; the living march.
use super::*;
use aoe_core::Formation;

/// A refusal after the members are validated is counted too.
#[test]
fn an_army_order_to_a_blocked_destination_is_counted_as_rejected() {
    let mut w = wide_world();
    let ids = army(&mut w, 2);
    let outside = WorldPosition::new(-4_096, -4_096);
    assert!(
        w.issue_formation_move(PlayerId(0), &ids, Formation::Line, outside, false, false)
            .is_err()
    );
    assert_eq!(w.route_metrics.attribution.group_orders_rejected, 1);
}
