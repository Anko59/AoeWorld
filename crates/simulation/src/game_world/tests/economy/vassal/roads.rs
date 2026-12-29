use super::*;

/// Road-search operations for one fresh, complete survey of domain `v`
/// (after any survey already running and one replan period, the
/// 1,200 ticks of `plan::REPLAN_TICKS`).
fn survey_operations(w: &mut GameWorld, v: EntityId) -> usize {
    use crate::game_world::economy::bridge::work;
    let _ = w.vassal_network(v);
    w.tick.0 += 1_200;
    work::take();
    let _ = w.vassal_network(v);
    work::take().operations
}

fn mill(w: &mut GameWorld, x: i32, y: i32) {
    w.insert_building(
        PlayerId(0),
        BuildingKind::Mill,
        TileRect::from_xywh(x, y, 2, 2),
        true,
    )
    .unwrap();
}

#[test]
fn a_survey_joins_the_standing_network_instead_of_the_castle() {
    let (mut w, v, _) = setup();
    w.set_fog_disabled(true);
    mill(&mut w, 150, 92);
    let first = survey_operations(&mut w, v);
    let roads: Vec<_> = w
        .vassal_network(v)
        .into_iter()
        .filter(|(kind, _, _)| *kind == BuildingKind::Road)
        .map(|(_, tile, _)| tile)
        .collect();
    assert!(!roads.is_empty());
    for tile in roads {
        let _ = w.insert_building(
            PlayerId(0),
            BuildingKind::Road,
            TileRect::from_xywh(tile.x, tile.y, 1, 1),
            true,
        );
    }
    // A new camp beside the built road joins it where it touches.
    mill(&mut w, 150, 95);
    let second = survey_operations(&mut w, v);
    assert!(
        second * 4 < first,
        "a survey over a built network took {second} operations, the first {first}"
    );
}
