use super::*;

#[test]
fn pending_detour_defers_both_transfer_selectors() {
    for posted in [false, true] {
        let (mut w, near, far) = detour_world();
        let at = WorldPosition::from_tile_center(TileCoord::new(416, 512)).unwrap();
        let offers = [(near, 1), (far, 1)].into();
        let pick = |w: &GameWorld| {
            w.steward_with_room(
                PlayerId(0),
                EntityId(u32::MAX),
                at,
                &Default::default(),
                posted.then_some(&offers),
            )
        };
        assert_eq!(pick(&w), None);
        let result = (0..32).find_map(|_| {
            w.advance();
            pick(&w)
        });
        assert_eq!(result.map(|(id, _)| id), Some(near));
    }
}

#[test]
fn blocked_corner_does_not_exclude_a_reachable_town() {
    let (mut w, _, steward) = active();
    let player = PlayerId(0);
    let at = WorldPosition::from_tile_center(TileCoord::new(10, 10)).unwrap();
    let pick = |w: &GameWorld| {
        w.steward_with_room(player, EntityId(u32::MAX), at, &Default::default(), None)
    };
    let (_, corner) = pick(&w).unwrap();
    let tile = corner.tile_floor();
    w.insert_building(
        player,
        BuildingKind::StoneWall,
        TileRect::from_xywh(tile.x, tile.y, 1, 1),
        true,
    )
    .unwrap();
    let (chosen, landing) = pick(&w).expect("other sides of the town are reachable");
    assert_eq!(chosen, steward);
    assert_ne!(landing.tile_floor(), tile);
    let stray = villager_at(&mut w, 10, 10);
    let ticks = 61 * w.config().tick_hz;
    advance(&mut w, ticks);
    pass(&mut w);
    assert!(
        w.economy
            .stewards
            .transfers
            .to(steward)
            .any(|id| id == stray)
    );
}

#[test]
fn a_villager_a_vassal_released_outside_every_domain_walks_to_a_steward_at_once() {
    let (mut w, _, steward) = active();
    let released = villager_at(&mut w, 10, 10);
    assert!(w.steward_take_in_released(released));
    assert!(
        w.economy
            .stewards
            .transfers
            .to(steward)
            .any(|id| id == released)
    );
    let inside = villager_at(&mut w, 62, 62);
    assert!(
        !w.steward_take_in_released(inside),
        "a villager already in a domain is left to that Steward's job pass"
    );
    let walking = w.unit(released).unwrap();
    assert!(walking.moving || walking.task == crate::UnitTask::Moving);
}
