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

fn assert_near(a: u64, b: u64, percent: u64) {
    assert!(a.abs_diff(b) * 100 <= a.max(b) * percent, "{a} and {b}");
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
fn pricing_a_long_road_never_discards_the_first_paid_column_step() {
    let mut w = land(Some(60), false);
    let ids: Vec<_> = (0..12)
        .map(|i| {
            let at = centre(20 + i % 3, 58 + i / 3);
            w.spawn_kind(PlayerId(0), UnitKind::Militia, at).unwrap()
        })
        .collect();
    let goal = centre(220, 60);
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, goal, false, false)
        .unwrap();
    // Enough to pay for a leg, less than the tiles in the road.
    for _ in 0..40 {
        w.fast_route_budget = Some(64);
        w.advance();
        if w.formations.columns[8] != 0 {
            break;
        }
    }
    assert!(w.formations.columns[9] > 64, "the road was priced");
    assert_eq!(w.formations.columns[1], 1, "the column moved");
    assert_eq!(w.formations.columns[4], 0, "no second tactical search");
    // The leg buys 48 steps. Its second segment used to be lost when
    // the column put the first 32 in its private route.
    let tail = ids
        .iter()
        .map(|id| w.units[w.lookup[id]].route.len())
        .max()
        .unwrap();
    assert!(tail > 32, "only {tail} steps kept after the first turn");
}

#[test]
fn nobody_watching_changes_nothing_about_what_a_road_gives() {
    let gain = |run: fn(Option<i32>, bool) -> (u64, u64), watched| {
        run(Some(60), watched).0 * 1_000 / run(None, watched).0
    };
    assert_near(gain(lone, true), gain(lone, false), 5);
    assert_near(gain(company, true), gain(company, false), 5);
}

/// The ticks a second soldier spends on a road that `build` lays beside the
/// way a first one took.
fn second_soldier(build: fn(&mut GameWorld, TileCoord)) -> u64 {
    let mut w = land(None, true);
    // Only a way that is one segment long is kept.
    let (from, to) = (centre(40, 60), centre(68, 60));
    let go = |w: &mut GameWorld| {
        let id = w.spawn_kind(PlayerId(0), UnitKind::Militia, from).unwrap();
        w.issue_move(id, to).unwrap();
        let on = walk(w, &[id], to).1;
        // Nobody stands at the goal when the next order names it.
        w.remove_unit(id);
        on
    };
    assert_eq!(go(&mut w), 0);
    for x in 30..90 {
        build(&mut w, TileCoord::new(x, 62));
    }
    go(&mut w)
}

#[test]
fn a_way_kept_from_before_a_road_is_planned_again_once_it_stands() {
    // A road the kept ways hear nothing of: the old way is served again.
    let unheard = second_soldier(|w, tile| {
        w.economy.roads.insert(tile);
    });
    assert_eq!(unheard, 0);
    assert!(second_soldier(GameWorld::road_finished) > 0);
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
