use super::*;

#[test]
fn a_newly_revealed_town_outranks_the_unit_we_were_chasing() {
    let (mut w, _) = setup();
    w.set_fog_disabled(false);
    let foe = PlayerId(1);
    w.initialize_village(foe, TileCoord::new(192, 190)).unwrap();
    w.introduce(ME, foe);
    let c = soldier(&mut w, UnitKind::Captain, 100, 103);
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    let scout = w.spawn_kind(foe, UnitKind::Militia, at(104, 100)).unwrap();
    w.issue_general_order(ME, g, GeneralOrder::Defeat(foe))
        .unwrap();
    let hz = w.config.tick_hz;
    advance(&mut w, hz);
    assert!(w.unit_visible_to(ME, scout));
    assert!(
        w.owner_captain_waypoints(c).unwrap()[0]
            .position
            .tile_floor()
            .x
            < 110
    );
    w.set_fog_disabled(true);
    advance(&mut w, hz);
    assert!(w.unit_visible_to(ME, scout));
    assert!(
        w.owner_captain_waypoints(c).unwrap()[0]
            .position
            .tile_floor()
            .x
            > 175
    );
}

#[test]
fn the_general_follows_the_rear_captain_and_stays_back_from_the_stronghold() {
    let (mut w, _) = setup();
    let first = soldier(&mut w, UnitKind::Captain, 110, 102);
    let rear = soldier(&mut w, UnitKind::Captain, 106, 101);
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    let captains = w
        .general_status(g)
        .unwrap()
        .armies
        .into_iter()
        .flatten()
        .map(|army| crate::ArmyReportView {
            army,
            position: w.unit(army.captain).unwrap().position,
            report: None,
            bridge: None,
            last_order: None,
        })
        .collect();
    let mut view = GeneralView {
        general: g,
        position: at(100, 100),
        order: GeneralOrder::Defeat(PlayerId(1)),
        captains,
        contact: Some(at(160, 100)),
        search: at(180, 90),
        barracks_nearby: true,
    };
    let plan = crate::TodaysGeneral.command(&view);
    assert_eq!(plan.follow, Some(w.unit(rear).unwrap().position));
    assert_eq!(plan.orders[0].captain, first);
    for a in &mut view.captains {
        a.position = at(158, 100);
    }
    assert_eq!(
        crate::TodaysGeneral.command(&view).follow,
        Some(at(144, 100))
    );
}

#[test]
fn stop_before_the_first_dispatch_holds_until_the_next_general_order() {
    let (mut w, _) = setup();
    let c = soldier(&mut w, UnitKind::Captain, 100, 103);
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    let order = GeneralOrder::Move(at(150, 103));
    w.issue_general_order(ME, g, order).unwrap();
    w.issue_stop(ME, c).unwrap();
    advance(&mut w, 40);
    assert_eq!(w.owner_captain_waypoints(c), None);
    assert_eq!(
        w.general_status(g).unwrap().armies[0].unwrap().state,
        ArmyState::PlayerOrder
    );
    w.issue_general_order(ME, g, order).unwrap();
    advance(&mut w, 40);
    assert!(w.owner_captain_waypoints(c).is_some());
}

#[test]
fn the_generals_arrival_alone_cannot_skip_a_queued_army_leg() {
    let (mut w, _) = setup();
    let c = soldier(&mut w, UnitKind::Captain, 100, 103);
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    w.issue_captain_pacify(ME, c, at(100, 180)).unwrap();
    let first = GeneralOrder::Move(at(106, 100));
    w.issue_general_order(ME, g, first).unwrap();
    w.issue_player_formation_move(ME, &[g], Formation::Line, at(150, 100), true, false)
        .unwrap();
    let ticks = 15 * w.config.tick_hz;
    advance(&mut w, ticks);
    assert_eq!(w.general_status(g).unwrap().order, Some(first));
    w.issue_stop(ME, c).unwrap();
    advance(&mut w, 40);
    assert_eq!(
        w.owner_captain_waypoints(c).unwrap()[0].position,
        at(106, 100)
    );
}

#[test]
fn a_shift_click_waits_for_the_column_even_across_a_save() {
    let (mut w, _) = setup();
    let c = soldier(&mut w, UnitKind::Captain, 100, 103);
    let held = soldier(&mut w, UnitKind::Captain, 100, 106);
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    let first = at(120, 103);
    let second = at(120, 140);
    w.issue_general_order(ME, g, GeneralOrder::Move(first))
        .unwrap();
    w.issue_player_formation_move(ME, &[g], Formation::Line, second, true, false)
        .unwrap();
    let mut w = reload(&w);
    advance(&mut w, 30);
    assert_eq!(
        w.general_status(g).unwrap().order,
        Some(GeneralOrder::Move(first))
    );
    assert_eq!(w.owner_captain_waypoints(c).unwrap()[0].position, first);
    assert!(w.owner_captain_waypoints(held).is_some());
    w.issue_stop(ME, held).unwrap();
    advance(&mut w, 1000);
    assert_eq!(
        w.general_status(g).unwrap().order,
        Some(GeneralOrder::Move(second))
    );
    assert!(w.unit(c).unwrap().position.tile_floor().y > 110);
    assert_eq!(
        w.general_status(g).unwrap().armies[1].unwrap().state,
        ArmyState::PlayerOrder
    );
    assert!(w.unit(held).unwrap().position.tile_floor().y < 110);
}

#[test]
fn a_sheltered_general_takes_orders_from_the_conqueror_after_release() {
    let (mut w, castle) = setup();
    let foe = PlayerId(1);
    w.initialize_village(foe, TileCoord::new(192, 190)).unwrap();
    let g = soldier(&mut w, UnitKind::General, 94, 92);
    w.issue_garrison(ME, g, castle).unwrap();
    advance(&mut w, 60);
    assert!(w.unit(g).is_none());
    w.transfer_buildings(ME, foe, &[castle]);
    w.issue_ungarrison(foe, castle, Some(g)).unwrap();
    let order = GeneralOrder::Move(at(150, 100));
    w.issue_general_order(foe, g, order).unwrap();
    assert_eq!(w.general_status(g).unwrap().order, Some(order));
}

#[test]
fn sheltering_the_general_keeps_the_armies_marching() {
    let (mut w, castle) = setup();
    let c = soldier(&mut w, UnitKind::Captain, 100, 103);
    let g = soldier(&mut w, UnitKind::General, 94, 92);
    let order = GeneralOrder::Move(at(172, 105));
    w.issue_general_order(ME, g, order).unwrap();
    advance(&mut w, 20);
    let march = w.owner_captain_waypoints(c).unwrap();
    w.issue_garrison(ME, g, castle).unwrap();
    advance(&mut w, 150);
    assert!(w.unit(g).is_none());
    assert_eq!(w.owner_captain_waypoints(c), Some(march));
    let mut loaded = reload(&w);
    assert!(loaded.unit(g).is_none());
    loaded.issue_ungarrison(ME, castle, Some(g)).unwrap();
    assert_eq!(loaded.general_of(c), Some(g));
    assert_eq!(loaded.general_status(g).unwrap().order, Some(order));
    w.issue_ungarrison(ME, castle, Some(g)).unwrap();
    assert_eq!(w.general_status(g).unwrap().order, Some(order));
}

#[test]
fn a_new_commission_waits_for_troops_before_moving_or_chasing_an_enemy() {
    let (mut w, castle) = setup();
    w.set_fog_disabled(true);
    let enemy = PlayerId(1);
    w.initialize_village(enemy, TileCoord::new(192, 190))
        .unwrap();
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    w.issue_general_order(
        ME,
        g,
        GeneralOrder::Form {
            captains: 1,
            gather: at(120, 110),
        },
    )
    .unwrap();
    advance(&mut w, 30);
    let ticks = w.building(castle).unwrap().production_queue[0].total_ticks as u32;
    w.issue_manager_reserve(ME, None).unwrap();
    w.issue_general_order(ME, g, GeneralOrder::Defeat(enemy))
        .unwrap();
    let mut w = reload(&w);
    advance(&mut w, ticks + 100);
    let row = w.general_status(g).unwrap().armies[0].unwrap();
    assert_eq!((row.state, row.soldiers), (ArmyState::Joining, 0));
    assert!(w.unit(row.captain).unwrap().position.tile_floor().x < 100);
    assert_eq!(w.owner_captain_waypoints(row.captain), None);
    assert_eq!(w.counters()["general_dispatches"], 0);
    w.issue_general_order(ME, g, GeneralOrder::Move(at(160, 110)))
        .unwrap();
    advance(&mut w, 80);
    assert_eq!(w.owner_captain_waypoints(row.captain), None);
    assert_eq!(w.counters()["general_dispatches"], 0);
}
