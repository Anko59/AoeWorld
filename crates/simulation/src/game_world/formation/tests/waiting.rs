use super::*;

#[test]
fn ride_refusal_counts_the_carrier_waiting_for_a_route() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::new(x * 1024, y * 1024);
    let ids = [30, 32].map(|x| w.spawn_militia(PlayerId(0), at(x, 30)).unwrap());
    w.set_human_seats(&[PlayerId(1)]);
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        at(130, 30),
        false,
        false,
    )
    .unwrap();
    let leader = w.units[w.lookup[&ids[0]]].formation.unwrap();
    w.units[w.lookup[&leader]].state.planning = true;
    w.advance_formations(&mut Vec::new(), &mut Default::default());
    let refusals = w.group_ride_refusals().collect::<BTreeMap<_, _>>();
    assert_eq!(refusals["route_wait"], 1);
    assert_eq!(refusals.values().sum::<u64>(), 1);
}

#[test]
fn a_plain_move_group_in_contact_is_not_refused_a_ride() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(aoe_core::TileCoord::new(x, y)).unwrap();
    let ids = [70, 71, 72, 73].map(|x| w.spawn_militia(PlayerId(0), at(x, 70)).unwrap());
    w.set_human_seats(&[PlayerId(1)]);
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        at(130, 70),
        false,
        false,
    )
    .unwrap();
    let leader = w.units[w.lookup[&ids[0]]].formation.unwrap();
    w.units[w.lookup[&leader]].state.planning = false;
    // An enemy inside the group's contact ground, ahead of its members.
    w.spawn_militia(PlayerId(2), at(85, 70)).unwrap();
    let refusals = |w: &GameWorld, name: &str| {
        w.group_ride_refusals()
            .find(|(n, _)| *n == name)
            .map_or(0, |(_, n)| n)
    };
    let before = refusals(&w, "enemy_plain_move");
    w.advance_formations(&mut Vec::new(), &mut Default::default());
    // Task 3 of #1780: contact is a wake, not a ride refusal, for a plain move.
    assert_eq!(
        refusals(&w, "enemy_plain_move"),
        before,
        "a plain-move group was refused a ride for contact"
    );
}

#[test]
fn members_keep_their_targets_while_the_carrier_waits_for_a_route() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(aoe_core::TileCoord::new(x, y)).unwrap();
    let ids = (0..6)
        .map(|n| {
            w.spawn_militia(PlayerId(0), at(100 + n % 3, 100 + n / 3))
                .unwrap()
        })
        .collect::<Vec<_>>();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        at(160, 100),
        false,
        true,
    )
    .unwrap();
    let leader = w.units[w.lookup[&ids[0]]].formation.unwrap();
    let targets = |w: &mut GameWorld, waiting: bool, shift: i32| {
        w.units[w.lookup[&leader]].state.planning = waiting;
        let mut group = w.formations.remove(&leader).unwrap();
        group.anchor.x += shift;
        w.prepare_group_targets(leader, &mut group);
        let targets = group.members.iter().map(|m| m.target).collect::<Vec<_>>();
        w.formations.insert(leader, group);
        targets
    };
    let before = targets(&mut w, false, 0);
    // Slots recomputed around a drifting anchor: a waiting group keeps its
    // targets, so members stand instead of stepping back and forth.
    assert_eq!(targets(&mut w, true, 1024), before);
    let marching = targets(&mut w, false, 0);
    assert_ne!(marching, before);
}

#[test]
fn members_steered_counts_each_proposed_member_once() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(aoe_core::TileCoord::new(x, y)).unwrap();
    let ids = (0..6)
        .map(|n| {
            w.spawn_militia(PlayerId(0), at(100 + n % 3, 100 + n / 3))
                .unwrap()
        })
        .collect::<Vec<_>>();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        at(180, 100),
        false,
        false,
    )
    .unwrap();
    let leader = w.units[w.lookup[&ids[0]]].formation.unwrap();
    assert_eq!(w.members_steered(), 0);
    w.advance_formations(&mut Vec::new(), &mut Default::default());
    // Preparation walks the members more than once; only a proposal counts.
    assert_eq!(w.members_steered(), 6);
    w.formations.get_mut(&leader).unwrap().members[5].detached = true;
    w.advance_formations(&mut Vec::new(), &mut Default::default());
    assert_eq!(
        w.members_steered(),
        6 + 5,
        "a detached member is not proposed"
    );
}

#[test]
fn route_failure_issuer_moves_with_a_formation_carrier() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let player = PlayerId(0);
    let ids = [20, 22].map(|x| {
        world
            .spawn_kind(
                player,
                UnitKind::Militia,
                WorldPosition::new(x * 1024, 20 * 1024),
            )
            .unwrap()
    });
    world.with_order_issuer(crate::OrderIssuer::Player, |world| {
        world
            .issue_formation_move(
                player,
                &ids,
                Formation::Line,
                WorldPosition::new(120 * 1024, 20 * 1024),
                false,
                false,
            )
            .unwrap();
    });
    let carrier = world.units[world.lookup[&ids[0]]].formation.unwrap();
    let replacement = ids.into_iter().find(|&id| id != carrier).unwrap();
    world.hand_over_route(carrier, replacement);
    assert_eq!(
        world.units[world.lookup[&replacement]].route_issuer,
        Some(crate::OrderIssuer::Player)
    );
}

#[test]
fn an_unseen_group_still_forming_rides_on_its_blended_slots() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(aoe_core::TileCoord::new(x, y)).unwrap();
    let ids = (0..6)
        .map(|n| {
            w.spawn_militia(PlayerId(0), at(30 + n % 3, 30 + n / 3))
                .unwrap()
        })
        .collect::<Vec<_>>();
    w.set_human_seats(&[PlayerId(1)]);
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        at(220, 30),
        false,
        false,
    )
    .unwrap();
    let leader = w.units[w.lookup[&ids[0]]].formation.unwrap();
    let rides = |w: &GameWorld| w.group_rides(leader, &w.formations[&leader]);
    assert!(
        (1..=600).any(|_| {
            w.advance_movement();
            w.refill_route_budgets();
            rides(&w)
        }),
        "the unseen group never rode"
    );
    // Forming again over the next 64 tiles: the group still rides, and
    // each member lands on the slot steering aims it at.
    let group = w.formations.get_mut(&leader).unwrap();
    group.form_start = group.progress;
    group.form_distance = 64 * 1024;
    assert!(rides(&w), "a forming group no longer keeps from riding");
    assert!(w.place_riding_group(leader, &mut Vec::new()));
    let group = &w.formations[&leader];
    for member in &group.members {
        let slot = group.progress + i64::from(group.slot_offset(member).y);
        assert_eq!(member.target_progress, slot.clamp(0, group.path.end()));
    }
}

#[test]
fn a_member_far_behind_its_slot_is_set_on_it_while_the_group_rides() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(aoe_core::TileCoord::new(x, y)).unwrap();
    let ids = (0..6)
        .map(|n| {
            w.spawn_militia(PlayerId(0), at(30 + n % 3, 30 + n / 3))
                .unwrap()
        })
        .collect::<Vec<_>>();
    w.set_human_seats(&[PlayerId(1)]);
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        at(220, 30),
        false,
        false,
    )
    .unwrap();
    let leader = w.units[w.lookup[&ids[0]]].formation.unwrap();
    let rides = |w: &GameWorld| w.group_rides(leader, &w.formations[&leader]);
    assert!(
        (1..=600).any(|_| {
            w.advance_movement();
            w.refill_route_budgets();
            rides(&w)
        }),
        "the unseen group never rode"
    );
    // A member left eight tiles behind its slot (a refused placement in a
    // town): nobody watches, so the group rides on and the member rides
    // along the path until it is back on its slot (B3, #978).
    w.formations.get_mut(&leader).unwrap().members[0].progress -= 8 * 1024;
    assert!(rides(&w), "a stranded member held the unseen group back");
    let behind = |w: &GameWorld| {
        let group = &w.formations[&leader];
        let member = &group.members[0];
        group.progress + i64::from(group.slot_offset(member).y) - member.progress
    };
    assert!(behind(&w) > 6 * 1024);
    assert!(
        (1..=600).any(|_| {
            w.advance_movement();
            w.refill_route_budgets();
            behind(&w) <= 1024
        }),
        "the stranded member never caught up"
    );
}
