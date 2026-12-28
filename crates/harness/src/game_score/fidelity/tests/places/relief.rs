use super::*;

#[test]
fn a_relief_column_needs_a_walled_castle_and_a_gate() {
    let mut world = plain();
    for (kind, x) in [
        (BuildingKind::Castle, 192),
        (BuildingKind::TownCenter, 200),
        (BuildingKind::StoneWall, 185),
    ] {
        let rules = kind.rules();
        assert_eq!(
            build(
                &mut world,
                kind,
                std::iter::once(TileRect::from_xywh(x, 192, rules.side, rules.depth))
            ),
            1
        );
    }
    stand(&mut world, PlayerId(0), TileCoord::new(230, 201), 10);
    stand(&mut world, PlayerId(1), TileCoord::new(164, 201), 35);
    assert!(game(&world, NO_MAP).strongholds().is_empty());
    let kind = BuildingKind::StoneGate;
    let rules = kind.rules();
    assert_eq!(
        build(
            &mut world,
            kind,
            std::iter::once(TileRect::from_xywh(185, 193, rules.side, rules.depth))
        ),
        1
    );
    let moments = game(&world, NO_MAP).moments(Kind::Relief, 1, 1);
    assert_eq!(moments.len(), 1);
    let mut relief =
        crate::game_score::fidelity::encounters::relief::Relief::begin(&mut world, &moments[0])
            .unwrap();
    relief.observe(&mut world, 60);
    for second in 61..=150 {
        for _ in 0..world.config().tick_hz {
            world.advance();
        }
        relief.observe(&mut world, second);
    }
    let mut figures = Default::default();
    relief.finish(&mut world, &mut figures);
    assert_eq!(figures["called"], 10.0);
    assert!(figures["arrived"] > 0.0);
    assert!(figures["relief"] > 0.0);
    assert!(figures.contains_key("gate"));
    assert!(figures.contains_key("held"));
}
