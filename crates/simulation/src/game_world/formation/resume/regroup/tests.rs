use super::*;
use aoe_core::{Seed, WorldConfig};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn world() -> GameWorld {
    GameWorld::new(WorldConfig::new(192, 192, Seed(21)).unwrap()).unwrap()
}

#[test]
fn same_march_uses_one_carrier_without_losing_personal_queues() {
    let mut w = world();
    let player = PlayerId(0);
    let marker = w.shared_waypoint(at(116, 40), true);
    let mut members = Vec::new();
    for x in 33..41 {
        let id = w.spawn_militia(player, at(x, 40)).unwrap();
        let mut resume = Resume::new(at(116, x), marker);
        resume.after_building = true;
        let mut queue = PlayerMoveQueue::default();
        queue
            .pending
            .push_back(MovementWaypoint::individual(at(132, x), false));
        w.move_queues.insert(id, queue);
        members.push((id, resume));
    }
    let mut changed = Vec::new();
    w.resume_marches(members.clone(), &mut changed);
    assert_eq!(
        changed,
        members.iter().map(|(id, _)| *id).collect::<Vec<_>>()
    );
    assert_eq!(w.route_metrics.reformed_units, 8);
    assert_eq!(w.route_metrics.reformed_groups, 1);
    assert_eq!(w.route_metrics.attribution.group_orders, 1);
    for (x, (id, _)) in (33..41).zip(members) {
        assert_eq!(w.units[w.lookup[&id]].formation, Some(changed[0]));
        assert!(w.offensive_continuation(id).unwrap().after_building);
        assert_eq!(
            w.movement_waypoints(id),
            [marker, MovementWaypoint::individual(at(132, x), false)]
        );
    }
}

#[test]
fn orders_at_one_goal_keep_distinct_markers_and_private_approaches() {
    let mut w = world();
    let player = PlayerId(0);
    let a = w.shared_waypoint(at(116, 40), true);
    let b = w.shared_waypoint(at(116, 40), true);
    let mut ready = Vec::new();
    for (i, marker) in [a, b, a, b, a].into_iter().enumerate() {
        let x = if i == 4 { 111 } else { 40 + i as i32 };
        let id = w.spawn_militia(player, at(x, 40)).unwrap();
        ready.push((id, Resume::new(at(116, 40 + i as i32), marker)));
    }
    w.resume_marches(ready.clone(), &mut Vec::new());
    assert_eq!(w.route_metrics.reformed_units, 4);
    assert_eq!(w.route_metrics.reformed_groups, 2);
    for (i, (id, r)) in ready.iter().enumerate() {
        assert_eq!(w.movement_waypoints(*id)[0], r.marker);
        let leader = if i == 4 { *id } else { ready[i % 2].0 };
        assert_eq!(w.units[w.lookup[id]].formation, Some(leader));
    }
}

#[test]
fn distant_ai_soldiers_finish_a_fight_together_and_share_the_next_look() {
    let mut w = world();
    w.set_human_seats(&[PlayerId(5)]);
    let player = PlayerId(0);
    let goal = at(50, 40);
    let mut ids = Vec::new();
    for x in 40..44 {
        let id = w.spawn_militia(player, at(x, 40)).unwrap();
        let marker = w.shared_waypoint(goal, true);
        w.combat.resuming.insert(id, Resume::new(goal, marker));
        ids.push(id);
    }
    let mut changed = Vec::new();
    w.advance_resumes(&mut changed);
    assert!(changed.is_empty());
    assert_eq!(w.route_metrics.sector_looks, 1);
    assert_eq!(w.route_metrics.sector_support, 3);
    w.tick.0 += w.config.ticks(4);
    w.advance_resumes(&mut changed);
    assert_eq!(changed, ids);
    assert_eq!(w.route_metrics.reformed_groups, 1);
    assert_eq!(w.route_metrics.reformed_units, 4);
    for &id in &ids {
        assert_eq!(w.movement_waypoints(id)[0].position, goal);
        assert!(w.has_collective_look(id));
    }
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(5),
        region: TileRect::from_xywh(32, 32, 32, 32),
        unit_zoom: true,
    }]);
    for id in ids {
        assert!(!w.has_collective_look(id));
    }
}

/// A distant soldier whose own order still marches rejoins that march's
/// slots. It is never laid out as a second march about the same marker.
#[test]
fn a_distant_soldier_whose_own_march_is_live_is_not_regrouped() {
    let mut w = world();
    w.set_human_seats(&[PlayerId(5)]);
    let player = PlayerId(0);
    let goal = at(150, 40);
    let marching: Vec<_> = (40..46)
        .map(|x| w.spawn_militia(player, at(x, 40)).unwrap())
        .collect();
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        player,
        &marching,
        aoe_core::Formation::Line,
        goal,
        false,
        true,
    )
    .unwrap();
    let marker = w.formations.iter().next().unwrap().1.marker;
    assert_ne!(marker.order_id, 0);
    let live: BTreeSet<u32> = [marker.order_id].into();
    let straggler = w.spawn_militia(player, at(60, 60)).unwrap();
    let resume = Resume::new(goal, marker);
    assert!(w.returning_march(straggler, resume, &live).is_none());
    // With no live march of that order it is regrouped, as before.
    assert!(
        w.returning_march(straggler, resume, &BTreeSet::new())
            .is_some()
    );
}

/// Soldiers who come back together march on in the shape their army had, and
/// two armies of different shapes never merge into one.
#[test]
fn regrouped_soldiers_keep_the_formation_the_player_chose() {
    let mut w = world();
    let player = PlayerId(0);
    let forms = [Formation::Staggered, Formation::Flank];
    let marker = w.shared_waypoint(at(116, 40), true);
    let mut ready = Vec::new();
    for x in 0..8 {
        let id = w.spawn_militia(player, at(33 + x, 40)).unwrap();
        let mut resume = Resume::new(at(116, 36 + x), marker);
        resume.form = forms[x as usize % 2];
        ready.push((id, resume));
    }
    w.resume_marches(ready.clone(), &mut Vec::new());
    assert_eq!(w.route_metrics.reformed_groups, 2);
    for (id, resume) in ready {
        assert_eq!(w.formation(id), Some(resume.form));
    }
    // A member that leaves its army remembers the shape.
    let ids: Vec<_> = (0..6)
        .map(|n| w.spawn_militia(player, at(40 + n, 80)).unwrap())
        .collect();
    w.issue_formation_move(player, &ids, Formation::Flank, at(150, 80), false, true)
        .unwrap();
    assert_eq!(
        w.offensive_continuation(ids[2]).unwrap().form,
        Formation::Flank
    );
}

/// Half of an unseen army stands beyond a line of the grid that sorts who comes
/// back together. Both halves go to the places their army had, not to two
/// blocks about one marker.
#[test]
fn an_army_that_comes_back_in_two_parts_keeps_its_own_places() {
    let mut w = world();
    w.set_human_seats(&[PlayerId(5)]);
    let player = PlayerId(0);
    let marker = w.shared_waypoint(at(150, 48), true);
    let mut ready = Vec::new();
    for n in 0..24 {
        let id = w
            .spawn_militia(player, at(40 + n % 4, 42 + n / 4 * 2))
            .unwrap();
        let place = at(149 + n % 4, 42 + n / 4 * 2);
        ready.push((id, Resume::new(place, marker)));
    }
    w.resume_marches(ready.clone(), &mut Vec::new());
    assert_eq!(w.route_metrics.reformed_groups, 2);
    assert_eq!(w.route_metrics.reformed_units, 24);
    for (id, resume) in &ready {
        assert_eq!(w.formation_destination_slot(*id), Some(resume.slot));
    }
    for _ in 0..4000 {
        w.advance();
    }
    for (id, resume) in ready {
        let stands = w.unit(id).unwrap().position;
        assert!(path::distance(stands, resume.slot) <= 1024, "{id:?}");
    }
}

/// Men who come back one by one while others of their order still march are
/// gathered into columns on the way. That takes nobody's place away.
#[test]
fn men_gathered_on_the_way_back_keep_their_places_and_their_order() {
    let mut w = world();
    w.set_human_seats(&[PlayerId(5)]);
    w.set_column_turn(16);
    w.prepare_navigation(&|| false).unwrap();
    let marker = w.shared_waypoint(at(150, 48), true);
    let mut men = Vec::new();
    for n in 0..6 {
        let id = w.spawn_militia(PlayerId(0), at(40, 48 + n)).unwrap();
        let resume = Resume::new(at(152, 42 + n), marker);
        w.resume_one(id, resume);
        men.push((id, resume));
    }
    for _ in 0..80 {
        w.advance();
    }
    assert_eq!(w.formations.columns[7], 6);
    assert_eq!(w.formations.len(), 1);
    for (id, resume) in men {
        assert_eq!(w.formation_destination_slot(id), Some(resume.slot));
        assert_eq!(w.movement_waypoints(id)[0], marker);
    }
}

/// A wall on the way is broken by men who have no place beyond it yet: each
/// remembers the marker alone. They form up about it, not on one point.
#[test]
fn men_who_broke_a_wall_together_do_not_all_go_to_the_marker() {
    let mut w = world();
    w.set_human_seats(&[PlayerId(5)]);
    w.set_column_turn(16);
    w.prepare_navigation(&|| false).unwrap();
    let goal = at(150, 48);
    let places = |w: &GameWorld, men: &[(EntityId, Resume)]| {
        men.iter()
            .map(|(id, _)| w.formation_destination_slot(*id).unwrap())
            .map(|p| (p.x, p.y))
            .collect::<BTreeSet<_>>()
    };
    // Together in one group, and one by one, gathered on the way.
    for (y, together) in [(48, true), (75, false)] {
        let marker = w.shared_waypoint(goal, true);
        let men: Vec<_> = (0..6)
            .map(|n| w.spawn_militia(PlayerId(0), at(40, y + n)).unwrap())
            .map(|id| (id, Resume::new(goal, marker)))
            .collect();
        if together {
            w.resume_marches(men.clone(), &mut Vec::new());
            assert_eq!(places(&w, &men).len(), 6);
            continue;
        }
        for (id, resume) in &men {
            w.resume_one(*id, *resume);
        }
        let before = w.formations.columns[7];
        for _ in 0..80 {
            w.advance();
        }
        assert_eq!(w.formations.columns[7] - before, 6);
        assert_eq!(places(&w, &men).len(), 6);
    }
}
