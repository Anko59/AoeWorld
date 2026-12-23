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

/// A soldier that left its block takes the same place in it again, and the
/// others keep theirs.
#[test]
fn a_returning_soldier_takes_its_own_slot_again() {
    let mut w = world();
    let player = PlayerId(0);
    let ids: Vec<_> = (0..12)
        .map(|n| w.spawn_militia(player, at(40 + n % 4, 40 + n / 4)).unwrap())
        .collect();
    w.issue_formation_move(player, &ids, Formation::Staggered, at(150, 40), false, true)
        .unwrap();
    for _ in 0..40 {
        w.advance();
    }
    let slots = |w: &GameWorld| {
        ids.iter()
            .map(|&id| w.formation_destination_slot(id))
            .collect::<Vec<_>>()
    };
    let before = slots(&w);
    let anchor = w.formation_anchor(ids[0]).unwrap();
    // The carrier is one of them: its route passes on and stays.
    let ready: Vec<_> = [ids[0], ids[5]]
        .into_iter()
        .map(|id| (id, w.offensive_continuation(id).unwrap()))
        .collect();
    w.leave_groups(&[ids[0], ids[5]]);
    assert_eq!(slots(&w)[5], None);
    w.resume_marches(ready, &mut Vec::new());
    assert_eq!(w.route_metrics.rejoined_units, 2);
    assert_eq!(w.route_metrics.reformed_groups, 0);
    assert_eq!(slots(&w), before);
    assert_eq!(w.formation_anchor(ids[0]), Some(anchor));
    let carrier = w.units[w.lookup[&ids[0]]].formation;
    assert!(
        ids.iter()
            .all(|id| w.units[w.lookup[id]].formation == carrier)
    );
}

/// A villager can share its order, and so its marker, with a lone soldier.
/// Back from a fight it walks on by itself, never as a soldier of a block.
#[test]
fn a_villager_never_joins_the_formation_that_shares_its_order() {
    let mut w = world();
    let player = PlayerId(0);
    let goal = at(116, 40);
    let soldier = w.spawn_militia(player, at(40, 40)).unwrap();
    let villager = w
        .spawn_kind(player, UnitKind::Villager, at(41, 41))
        .unwrap();
    w.issue_attack_move(soldier, goal).unwrap();
    w.share_selection_waypoint(&[soldier], goal, false, true);
    let marker = w.movement_waypoints(soldier)[0];
    assert_ne!(marker.order_id, 0);
    w.resume_marches(vec![(villager, Resume::new(goal, marker))], &mut Vec::new());
    assert_eq!(w.route_metrics.rejoined_units, 0);
    assert_eq!(w.units[w.lookup[&villager]].formation, None);
    assert_eq!(w.attached_members(soldier), [soldier]);
}

/// A waypoint queued for some of the soldiers stays theirs when a comrade
/// without it comes back to the same army.
#[test]
fn a_waypoint_of_some_soldiers_is_never_given_to_the_whole_army() {
    let mut w = world();
    let player = PlayerId(0);
    let marker = w.shared_waypoint(at(116, 40), true);
    let extra = w.shared_waypoint(at(150, 90), true);
    let ids: Vec<_> = (0..3)
        .map(|n| w.spawn_militia(player, at(40 + n, 40)).unwrap())
        .collect();
    let resume = Resume::new(at(116, 40), marker);
    for &id in &[ids[0], ids[2]] {
        w.move_queues
            .entry(id)
            .or_default()
            .pending
            .push_back(extra);
    }
    for &id in &ids {
        w.resume_marches(vec![(id, resume)], &mut Vec::new());
    }
    assert_eq!(w.route_metrics.rejoined_units, 2);
    assert_eq!(w.attached_members(ids[0]), ids);
    assert_eq!(w.movement_waypoints(ids[0]), [marker, extra]);
    assert_eq!(w.movement_waypoints(ids[1]), [marker]);
    assert_eq!(w.movement_waypoints(ids[2]), [marker, extra]);
}

/// Soldiers who come back together march on in the shape their army had, and
/// two armies of different shapes never merge into one.
#[test]
fn regrouped_soldiers_keep_the_formation_the_player_chose() {
    let mut w = world();
    let player = PlayerId(0);
    let forms = [Formation::Staggered, Formation::Flank];
    let markers = forms.map(|_| w.shared_waypoint(at(116, 40), true));
    let mut ready = Vec::new();
    for x in 0..8 {
        let id = w.spawn_militia(player, at(33 + x, 40)).unwrap();
        let mut resume = Resume::new(at(116, 36 + x), markers[x as usize % 2]);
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

/// The first soldier ready starts the march again alone. The army that grows
/// from it is as wide as its slots, or it would not narrow for a bridge.
#[test]
fn an_army_rebuilt_one_by_one_knows_its_width_and_its_widest_body() {
    let mut w = world();
    let player = PlayerId(0);
    let ids: Vec<_> = (0..16)
        .map(|n| {
            let kind = [UnitKind::Militia, UnitKind::Knight][usize::from(n >= 8)];
            w.spawn_kind(player, kind, at(36 + n % 8, 40 + n / 8))
                .unwrap()
        })
        .collect();
    w.issue_formation_move(player, &ids, Formation::Line, at(116, 40), false, true)
        .unwrap();
    let size = |w: &GameWorld| {
        let group = w.formations.iter().next().unwrap().1;
        (group.half_width, group.gap, group.narrow_gap)
    };
    let before = size(&w);
    let ready: Vec<_> = ids
        .iter()
        .map(|&id| (id, w.offensive_continuation(id).unwrap()))
        .collect();
    w.leave_groups(&ids);
    for soldier in ready {
        w.resume_marches(vec![soldier], &mut Vec::new());
    }
    assert_eq!(w.attached_members(ids[0]), ids);
    let (width, gap, narrow) = size(&w);
    assert_eq!((gap, narrow), (before.1, before.2));
    let group = w.formations.get(&ids[0]).unwrap();
    let side = group.members.iter().map(|m| m.offset.x.abs()).max();
    assert_eq!(width, side.unwrap() + gap / 2);
    assert!(width * 2 >= before.0, "{width} of {}", before.0);
}

/// An army behind a wall is near, but there is no way to it: the soldier
/// walks its own route. A comrade on the army's side of the wall rejoins.
#[test]
fn a_soldier_never_joins_an_army_it_cannot_walk_to() {
    let mut w = world();
    let player = PlayerId(0);
    for y in 0..192 {
        w.economy.blocked_tiles.insert(TileCoord::new(60, y));
    }
    let army: Vec<_> = (0..6)
        .map(|n| w.spawn_militia(player, at(64 + n % 3, 40 + n / 3)).unwrap())
        .collect();
    w.issue_formation_move(player, &army, Formation::Line, at(150, 40), false, true)
        .unwrap();
    let marker = w.formations.iter().next().unwrap().1.marker;
    // A trebuchet is wider than any region bucket and rejoins all the same.
    let kinds = [UnitKind::Militia, UnitKind::Trebuchet];
    let mut ready = Vec::new();
    for x in [56, 72] {
        for (n, kind) in kinds.into_iter().enumerate() {
            let id = w
                .spawn_kind(player, kind, at(x, 44 + 4 * n as i32))
                .unwrap();
            ready.push((id, Resume::new(at(150, 40), marker)));
        }
    }
    w.resume_marches(ready.clone(), &mut Vec::new());
    assert_eq!(w.route_metrics.rejoined_units, 2);
    let carrier = w.units[w.lookup[&army[0]]].formation;
    for (n, (id, _)) in ready.into_iter().enumerate() {
        assert_eq!(w.units[w.lookup[&id]].formation == carrier, n >= 2, "{n}");
    }
}
