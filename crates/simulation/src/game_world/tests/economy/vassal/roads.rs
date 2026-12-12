use super::*;

#[test]
fn roads_connect_a_work_point_after_the_first_sixty_four_nodes() {
    let (mut w, v, _) = setup();
    w.set_fog_disabled(true);
    for n in 0..70 {
        w.insert_building(
            PlayerId(0),
            BuildingKind::Mill,
            TileRect::from_xywh(40 + n % 10 * 5, 115 + n / 10 * 5, 2, 2),
            true,
        )
        .unwrap();
    }
    let far = TileRect::from_xywh(170, 90, 2, 2);
    w.insert_building(PlayerId(0), BuildingKind::Mill, far, true)
        .unwrap();
    let access = TileRect::from_xywh(169, 89, 4, 4);
    assert!(
        w.vassal_network(v)
            .iter()
            .any(|(kind, tile, _)| *kind == BuildingKind::Road
                && access.contains(*tile)
                && !far.contains(*tile))
    );
}

#[test]
fn a_road_plan_reads_each_tile_once_across_its_polls() {
    use crate::game_world::economy::bridge::work;

    let (mut w, v, _) = setup();
    w.set_fog_disabled(true);
    for n in 0..70 {
        w.insert_building(
            PlayerId(0),
            BuildingKind::Mill,
            TileRect::from_xywh(40 + n % 10 * 5, 115 + n / 10 * 5, 2, 2),
            true,
        )
        .unwrap();
    }
    work::take();
    assert!(!w.vassal_network(v).is_empty());
    let counts = work::take();
    assert!(counts.operations > 128, "the plan must span several polls");
    assert_eq!(counts.max_tile_reads, 1);
}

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
fn endpoints_in_one_cut_off_pocket_cost_one_flood() {
    let pocket = |mills: i32| {
        let (mut w, v, _) = setup();
        w.set_fog_disabled(true);
        // A sealed square: no road, and no bridge over dry ground, leaves it.
        let (min, max) = (TileCoord::new(130, 100), TileCoord::new(150, 120));
        for i in min.x..=max.x {
            for (x, y) in [
                (i, min.y),
                (i, max.y),
                (min.x, i - min.x + min.y),
                (max.x, i - min.x + min.y),
            ] {
                w.economy.blocked_tiles.insert(TileCoord::new(x, y));
            }
        }
        for n in 0..mills {
            mill(&mut w, 134 + n % 3 * 5, 104 + n / 3 * 5);
        }
        survey_operations(&mut w, v)
    };
    let (one, six) = (pocket(1), pocket(6));
    // The first endpoint floods the pocket; the other five stop at its edge.
    assert!(
        six < one + one / 2,
        "six endpoints in one pocket took {six} operations, one took {one}"
    );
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

#[test]
fn a_remote_survey_reaches_a_distant_work_point() {
    let (mut w, v, _) = setup();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_fog_disabled(true);
    let far = TileRect::from_xywh(170, 90, 2, 2);
    w.insert_building(PlayerId(0), BuildingKind::Mill, far, true)
        .unwrap();
    let access = TileRect::from_xywh(169, 89, 4, 4);
    let roads = w.vassal_network(v);
    assert!(
        roads.iter().any(|&(kind, t, _)| kind == BuildingKind::Road
            && access.contains(t)
            && !far.contains(t))
    );
}
