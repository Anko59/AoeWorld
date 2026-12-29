//! PR 8: friendly and enemy pairs pass at contact within three seconds,
//! with full bodies on a one-tile deck. Longer bank approaches are measured
//! separately by the three-versus-three recording below.
use super::*;

fn tile(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn two_players_meeting_on_a_one_tile_bridge() {
    let (mut world, worker) = setup();
    let bridge = build_crossing(&mut world, worker);
    advance(&mut world, 20 * 100);
    assert!(world.building(bridge).unwrap().is_complete());
    let west = (0..3)
        .map(|n| world.spawn_kind(PlayerId(0), UnitKind::Militia, tile(27 - n, 20)))
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let east = (0..3)
        .map(|n| world.spawn_kind(PlayerId(1), UnitKind::Militia, tile(36 + n, 20)))
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    for &id in &west {
        world.issue_move(id, tile(38, 20)).unwrap();
    }
    for &id in &east {
        world.issue_move(id, tile(25, 20)).unwrap();
    }
    let all = [west.clone(), east.clone()].concat();
    let (mut first_cross, mut all_across, mut last_move) = (None, None, 0);
    let mut previous = all
        .iter()
        .map(|&id| world.unit(id).unwrap().position)
        .collect::<Vec<_>>();
    for tick in 1..=2000_u32 {
        world.advance();
        for (n, &id) in all.iter().enumerate() {
            let at = world.unit(id).unwrap().position;
            if at != previous[n] {
                last_move = tick;
            }
            previous[n] = at;
        }
        let crossed = |ids: &[EntityId], past: bool, x: i32| {
            ids.iter()
                .filter(|&&id| (world.unit(id).unwrap().position.tile_floor().x >= x) == past)
                .count()
        };
        if first_cross.is_none() && (crossed(&west, true, 35) > 0 || crossed(&east, false, 29) > 0)
        {
            first_cross = Some(tick);
        }
        if all_across.is_none() && crossed(&west, true, 35) == 3 && crossed(&east, false, 29) == 3 {
            all_across = Some(tick);
        }
    }
    let at = |id: EntityId| world.unit(id).unwrap().position.tile_floor();
    let west_across = west.iter().filter(|&&id| at(id).x >= 35).count();
    let east_across = east.iter().filter(|&&id| at(id).x <= 28).count();
    let on_deck = all
        .iter()
        .filter(|&&id| (30..34).contains(&at(id).x))
        .count();
    let moving = all
        .iter()
        .filter(|&&id| world.unit(id).unwrap().moving)
        .count();
    eprintln!(
        "group-baseline bridge-head-on: first_cross={first_cross:?} all_across={all_across:?} last_position_change={last_move}"
    );
    // The design suspected a deadlock; there is none. Three units each side
    // PR 7 graded squeezing preserves the rebased bridge timing: 175/231/377.
    // PR 8 keeps this passing and makes the pass faster than 3 s (60 ticks)
    // from the first meeting.
    assert_eq!((west_across, east_across, on_deck, moving), (3, 3, 0, 0));
    // The crossing is unchanged; after it the idle militia of the two
    // players see each other and close in. Each looks on its own turn, one
    // tick in four, no longer every tick while fewer than 128 seekers wait
    // world-wide (#1026): the last step comes 3 ticks later, 380.
    // The builder stands against the bridge's end, no longer half a tile off
    // it, and the first man walks round them: 178/223/383. Sent away before
    // the march, they cost nobody a step: 175/220/327.
    assert_eq!(
        (first_cross, all_across, last_move),
        (Some(178), Some(223), 383)
    );
}
