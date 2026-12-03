use super::*;
#[test]
fn movement_ground_keeps_land_and_water_separate_when_bridges_change() {
    let mut world = coast();
    let (_, water) = bank(&world);
    let span = aoe_core::BridgeSpan::new(water, TileCoord::new(water.x + 4, water.y)).unwrap();
    let tile = TileCoord::new(water.x + 2, water.y);
    let next = TileCoord::new(tile.x + 1, tile.y);
    for bridged in [false, true, false] {
        let crate::Terrain::Map { overlay, .. } = &mut world.terrain else {
            unreachable!()
        };
        if bridged {
            overlay.add_bridge(span).unwrap();
            world.collision_opened(span.footprint());
        } else {
            overlay.remove_bridge(span);
            world.collision_closed(span.footprint());
        }
        assert_eq!(
            world
                .unit_tile_passable(UnitKind::Villager, tile, &|| false)
                .unwrap(),
            bridged
        );
        assert_eq!(
            world
                .unit_tile_passable(UnitKind::FishingShip, tile, &|| false)
                .unwrap(),
            !bridged
        );
        assert_eq!(
            world
                .unit_step_clear(UnitKind::Villager, tile, next)
                .unwrap(),
            bridged
        );
        assert_eq!(
            world
                .unit_step_clear(UnitKind::FishingShip, tile, next)
                .unwrap(),
            !bridged
        );
    }
}

#[test]
fn a_kept_naval_step_answers_as_the_ground_reads_do() {
    let mut world = coast();
    let (land, water) = bank(&world);
    // Reserved water tiles and the shore both refuse steps.
    for tile in [
        TileCoord::new(water.x + 3, water.y),
        TileCoord::new(water.x + 5, water.y + 1),
    ] {
        world.economy.blocked_tiles.insert(tile);
    }
    let kind = UnitKind::FishingShip;
    let open = |w: &GameWorld, t: TileCoord| {
        !w.economy.blocked_tiles.contains(&t) && w.unit_tile_passable(kind, t, &|| false).unwrap()
    };
    let edge = |w: &GameWorld, from: TileCoord, to: TileCoord| {
        let corners = from.x == to.x
            || from.y == to.y
            || (!w
                .economy
                .blocked_tiles
                .contains(&TileCoord::new(from.x, to.y))
                && !w
                    .economy
                    .blocked_tiles
                    .contains(&TileCoord::new(to.x, from.y)));
        corners && open(w, from) && open(w, to) && w.unit_step_clear(kind, from, to).unwrap()
    };
    for y in land.y - 3..=land.y + 3 {
        for x in land.x - 2..=water.x + 8 {
            open(&world, TileCoord::new(x, y));
        }
    }
    let mut answered = 0;
    for y in land.y - 2..=land.y + 2 {
        for x in land.x - 1..=water.x + 7 {
            let tile = TileCoord::new(x, y);
            for offset in [
                (-1, -1),
                (0, -1),
                (1, -1),
                (-1, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ] {
                let next = TileCoord::new(x + offset.0, y + offset.1);
                let (h, v) = (TileCoord::new(next.x, y), TileCoord::new(x, next.y));
                let expected = open(&world, next)
                    && edge(&world, tile, next)
                    && (offset.0 == 0
                        || offset.1 == 0
                        || (open(&world, h)
                            && open(&world, v)
                            && edge(&world, tile, h)
                            && edge(&world, tile, v)));
                // Every tile's ground was read above, so the step is known.
                assert_eq!(
                    world.naval_step_known(tile, offset),
                    Some(expected),
                    "{tile:?} {offset:?}"
                );
                answered += usize::from(expected);
            }
        }
    }
    assert!(answered > 0, "some water steps must be clear");
}
