use super::*;

/// The building half opens only the chunks that hold an enemy building. Over
/// an area slid across chunk and cell edges it must answer as a look at every
/// cell the area touches.
#[test]
fn enemy_buildings_are_met_as_by_a_look_at_every_cell() {
    let config = WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap();
    let mut w = GameWorld::new(config).unwrap();
    let (own, foe) = (PlayerId(0), PlayerId(1));
    for (player, x, y) in [
        (own, 40, 100),
        (foe, 63, 100),
        (foe, 130, 97),
        (own, 131, 97),
    ] {
        let tile = TileCoord::new(x, y);
        w.vision.building_chunks.add_tile(tile, player);
        w.vision.building_cells.add_cell_tile(tile, player);
    }
    let mut answers = [0; 2];
    for x in 0..200 {
        let area = TileRect::from_xywh(x, 96, 3, 3);
        let wide = TileRect::from_xywh(
            area.min.x - BUILDING_REACH_TILES,
            area.min.y - BUILDING_REACH_TILES,
            area.width() + 2 * BUILDING_REACH_TILES,
            area.height() + 2 * BUILDING_REACH_TILES,
        );
        let every = look_chunks(wide, PRESENCE_CELL_TILES)
            .any(|cell| w.vision.building_cells.players(cell).any(|p| p == foe));
        let met = w.contact_in(area, own);
        assert_eq!(met, every.then_some(Contact::Building), "area at {x}");
        answers[usize::from(every)] += 1;
    }
    assert!(answers.iter().all(|&n| n > 20), "{answers:?}");
}
