use super::*;

#[test]
fn gameplay_guide_describes_the_two_owner_march_modes() {
    let guide = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/gameplay/general.md"
    ));
    assert!(guide.contains("Plain moves\nkeep their destination"));
    assert!(guide.contains("On an attack-move"));
    assert!(guide.contains("enemy spotted by its General"));
}

#[test]
fn adoption_waits_for_a_march_order_before_forming_at_the_castle_exit() {
    let (mut w, _) = setup();
    let ids: Vec<_> = [UnitKind::Militia, UnitKind::Archer, UnitKind::BatteringRam]
        .into_iter()
        .enumerate()
        .map(|(n, kind)| soldier(&mut w, kind, 100 + n as i32 * 2, 100))
        .collect();
    let positions: Vec<_> = ids.iter().map(|&id| w.unit(id).unwrap().position).collect();
    let g = soldier(&mut w, UnitKind::General, 103, 103);
    advance(&mut w, 20);
    for (&id, position) in ids.iter().zip(positions) {
        assert_eq!(w.general_controller(id), Some(g));
        assert_eq!(w.formation(id), None, "adoption is not a march order");
        assert_eq!(w.unit(id).unwrap().position, position);
    }
    w.issue_move(g, at(145, 103)).unwrap();
    advance(&mut w, 10);
    assert!(ids.iter().all(|&id| w.formation(id).is_some()));
}
