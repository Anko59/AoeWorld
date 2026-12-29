//! Roads carry whoever goes the same way (#1642): 60 % faster on a road, a
//! march goes by one where that saves time, and land nobody watches gives
//! its walkers the same.
use super::*;
use aoe_core::Formation;

fn centre(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn land(road: Option<i32>, watched: bool) -> GameWorld {
    // Open fields with a map under it: only there a march plans its way.
    let mut w = crate::game_world::terrain_fixtures::build("gap").world;
    for id in w.units().map(|u| u.id).collect::<Vec<_>>() {
        w.remove_unit(id);
    }
    w.set_human_seats(&[PlayerId(1)]);
    if watched {
        fixture::watch_ai_march(&mut w);
    }
    if let Some(y) = road {
        for x in 10..240 {
            w.economy.roads.insert(TileCoord::new(x, y));
        }
    }
    w
}

/// The ticks `ids` take to stand near their goal, and how long `ids[0]`
/// stood on a road.
fn walk(w: &mut GameWorld, ids: &[EntityId], goal: WorldPosition) -> (u64, u64) {
    let mut on = 0;
    for tick in 1..20_000 {
        w.advance();
        let near = |id: &EntityId| {
            let at = w.unit(*id).unwrap().position;
            crate::game_world::movement_step::slots::squared(at, goal) < (6 * 1024_i64).pow(2)
        };
        on += u64::from(w.on_road(UnitKind::Militia, w.unit(ids[0]).unwrap().position));
        if ids.iter().all(near) {
            return (tick, on);
        }
    }
    panic!("never arrived");
}

fn lone(road: Option<i32>, watched: bool) -> (u64, u64) {
    let mut w = land(road, watched);
    let id = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, centre(20, 60))
        .unwrap();
    w.issue_move(id, centre(220, 60)).unwrap();
    walk(&mut w, &[id], centre(220, 60))
}

fn company(road: Option<i32>, watched: bool) -> (u64, u64) {
    let mut w = land(road, watched);
    let ids: Vec<_> = (0..12)
        .map(|i| {
            let at = centre(20 + i % 3, 58 + i / 3);
            w.spawn_kind(PlayerId(0), UnitKind::Militia, at).unwrap()
        })
        .collect();
    let goal = centre(220, 60);
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, goal, false, false)
        .unwrap();
    walk(&mut w, &ids, goal)
}

#[test]
fn a_walker_goes_by_a_road_beside_his_way_and_comes_sooner() {
    for watched in [true, false] {
        let (open, _) = lone(None, watched);
        let (road, on) = lone(Some(66), watched);
        assert!(on * 10 > road * 8, "{on} of {road} ticks on the road");
        assert!(road * 100 < open * 72, "{road} against {open}");
        // A road that saves nothing is left alone.
        assert_eq!(lone(Some(160), watched).1, 0);
    }
}

#[test]
fn a_company_gains_from_a_road_what_a_walker_gains() {
    for watched in [true, false] {
        let (open, _) = company(None, watched);
        let (road, _) = company(Some(60), watched);
        assert!(road * 100 < open * 72, "{road} against {open}");
    }
}

#[test]
fn a_short_stretch_of_road_still_saves_time() {
    let race = |length| {
        let mut w = land(None, true);
        for x in 30..30 + length {
            w.economy.roads.insert(TileCoord::new(x, 61));
        }
        let id = w
            .spawn_kind(PlayerId(0), UnitKind::Militia, centre(20, 60))
            .unwrap();
        let goal = centre(50, 60);
        w.issue_move(id, goal).unwrap();
        let mut on = 0;
        for tick in 1..1_000 {
            w.advance();
            let at = w.unit(id).unwrap().position;
            on += u64::from(w.on_road(UnitKind::Militia, at));
            if at.tile_floor() == goal.tile_floor() {
                return (tick, on);
            }
        }
        panic!("soldier did not reach the goal tile");
    };
    let (open, _) = race(0);
    // Six steps at 5/8 cost, less two diagonal approaches, save
    // about 1.4 tiles of walking.
    let (road, on) = race(7);
    assert!(
        on > 0 && road < open,
        "{on} road ticks, arrived in {road} against {open}"
    );
}
