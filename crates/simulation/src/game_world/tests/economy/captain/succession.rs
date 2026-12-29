//! No field promotion. The Castle purchase must reach surviving companies.
use super::*;
const ME: PlayerId = PlayerId(0);

fn reload(w: &GameWorld) -> GameWorld {
    let (restored, report) = crate::game_world::tests::snapshot_roundtrip::roundtrip(w, world());
    assert_eq!((report.units_lost, report.buildings_lost), (0, 0));
    restored
}

#[test]
fn the_next_paid_captain_walks_from_the_castle_before_he_can_command() {
    let (mut w, castle) = setup();
    let man = soldier(&mut w, UnitKind::Militia, 146, 104);
    let worker = soldier(&mut w, UnitKind::Engineer, 145, 105);
    let old = soldier(&mut w, UnitKind::Captain, 147, 106);
    let mix = [20, 10, 30, 40, 0];
    w.issue_captain_mix(ME, old, mix).unwrap();
    assert_eq!(w.captain_controller(worker), Some(old));
    w.kill_unit(w.lookup[&old]);
    assert!(w.captain_status(old).is_none());
    assert!(w.captain_controller(man).is_none());
    let mut w = reload(&w);
    let barracks = w
        .insert_building(
            ME,
            BuildingKind::Barracks,
            TileRect::from_xywh(104, 80, 3, 3),
            true,
        )
        .unwrap();
    assert!(w.issue_train(ME, barracks, UnitKind::Captain).is_err());
    w.economy.players.get_mut(&ME).unwrap().stockpile.gold = 799;
    assert!(w.issue_train(ME, castle, UnitKind::Captain).is_err());
    assert!(w.building(castle).unwrap().production_queue.is_empty());
    assert_eq!(w.captain_controller(man), None);
    w.economy.players.get_mut(&ME).unwrap().stockpile.gold = 800;
    let before = w.player_economy(ME).unwrap().stockpile;
    w.issue_train(ME, castle, UnitKind::Captain).unwrap();
    let after = w.player_economy(ME).unwrap().stockpile;
    assert_eq!(
        (before.food - after.food, before.gold - after.gold),
        (800, 800)
    );
    let ticks = w
        .building(castle)
        .unwrap()
        .production_queue
        .front()
        .unwrap()
        .total_ticks;
    assert_eq!(ticks, 60 * u64::from(w.config.tick_hz));
    advance(&mut w, ticks as u32 - 1);
    assert!(w.economy.captains.armies.is_empty());
    advance(&mut w, 80);
    let next = *w.economy.captains.armies.keys().next().unwrap();
    let start = w.unit(next).unwrap().position.tile_floor();
    assert!(start.x < 104);
    assert!(w.movement_order(next).is_some());
    assert_eq!(w.captain_status(next).unwrap().army_size, 0);
    assert_eq!(w.captain_controller(man), None);
    let mut w = reload(&w);
    assert_eq!(
        w.captain_status(next).unwrap().state,
        CaptainState::Marching
    );
    advance(&mut w, 300);
    let halfway = w.unit(next).unwrap().position.tile_floor();
    assert!(halfway.x > start.x && halfway.x < 138);
    assert_eq!(w.captain_controller(worker), None);
    advance(&mut w, 900);
    assert!(w.unit(next).unwrap().position.tile_floor().x >= 142);
    assert_eq!(w.captain_controller(man), Some(next));
    assert_eq!(w.captain_controller(worker), Some(next));
    let army = w.captain_status(next).unwrap();
    assert_eq!((army.army_size, army.mix), (2, mix));
    assert!(w.economy.captains.vacancies.is_empty());
}

#[test]
fn survivors_finish_the_march_hold_and_still_take_direct_orders() {
    let (mut w, _) = setup();
    let man = soldier(&mut w, UnitKind::Militia, 110, 110);
    let old = soldier(&mut w, UnitKind::Captain, 109, 110);
    w.issue_captain_pacify(ME, old, at(129, 110)).unwrap();
    advance(&mut w, 60);
    assert!(w.movement_order(man).is_some());
    w.kill_unit(w.lookup[&old]);
    advance(&mut w, 650);
    let arrived = w.unit(man).unwrap().position;
    assert!(arrived.tile_floor().x >= 126, "{arrived:?}");
    assert!(w.movement_order(man).is_none());
    let nearby = soldier(&mut w, UnitKind::Captain, 127, 116);
    w.claim_captain_unit(nearby, w.unit(man).unwrap());
    assert!(w.captain_of(man).is_none());
    w.kill_unit(w.lookup[&nearby]);
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(134, 110))
        .unwrap();
    w.issue_stance(PlayerId(1), &[enemy], aoe_core::CombatStance::NoAttack)
        .unwrap();
    advance(&mut w, 100);
    assert_eq!(w.unit(man).unwrap().position, arrived);
    assert_eq!(
        w.unit(man).unwrap().stance,
        aoe_core::CombatStance::Aggressive
    );
    w.issue_player_formation_move(
        ME,
        &[man],
        aoe_core::Formation::Line,
        at(117, 110),
        false,
        false,
    )
    .unwrap();
    advance(&mut w, 400);
    assert!(w.unit(man).unwrap().position.tile_floor().x < 120);
    assert!(w.captain_controller(man).is_none());
}

#[test]
fn a_replacement_lost_en_route_leaves_the_same_companies_waiting() {
    let (mut w, castle) = setup();
    let man = soldier(&mut w, UnitKind::Militia, 150, 110);
    let old = soldier(&mut w, UnitKind::Captain, 149, 110);
    w.kill_unit(w.lookup[&old]);
    w.issue_train(ME, castle, UnitKind::Captain).unwrap();
    advance(&mut w, 1250);
    let next = *w.economy.captains.armies.keys().next().unwrap();
    w.kill_unit(w.lookup[&next]);
    assert_eq!(w.economy.captains.vacancies.len(), 1);
    assert!(w.economy.captains.vacancies[&old].replacement.is_none());
    assert!(w.awaiting_captain(man));
    assert!(!w.awaiting_captain(next));
    w.kill_unit(w.lookup[&man]);
    assert!(w.economy.captains.waiting.is_empty());
    assert!(w.economy.captains.vacancies.is_empty());
}

#[test]
fn a_converted_soldier_cannot_leave_a_ghost_company_after_a_loss() {
    let (mut w, _) = setup();
    let man = soldier(&mut w, UnitKind::Militia, 110, 110);
    let worker = soldier(&mut w, UnitKind::Engineer, 111, 110);
    let old = soldier(&mut w, UnitKind::Captain, 109, 110);
    assert_eq!(w.captain_controller(man), Some(old));
    assert!(w.convert_unit(man, PlayerId(1), &mut Vec::new()));
    assert_eq!(w.captain_of(man), None);
    assert_eq!(w.captain_status(old).unwrap().army_size, 1);
    w.kill_unit(w.lookup[&old]);
    let mut w = reload(&w);
    assert!(w.awaiting_captain(worker));
    assert!(w.convert_unit(worker, PlayerId(1), &mut Vec::new()));
    assert!(reload(&w).economy.captains.vacancies.is_empty());
}

#[test]
fn a_replacements_own_mix_survives_the_walk() {
    let (mut w, castle) = setup();
    let soldier_id = soldier(&mut w, UnitKind::Militia, 146, 104);
    let old = soldier(&mut w, UnitKind::Captain, 147, 106);
    w.kill_unit(w.lookup[&old]);
    w.issue_train(ME, castle, UnitKind::Captain).unwrap();
    let ticks = 60 * w.config.tick_hz;
    advance(&mut w, ticks + 80);
    let next = *w.economy.captains.armies.keys().next().unwrap();
    assert!(w.awaiting_captain(next));
    let mix = [0, 0, 100, 0, 0];
    w.issue_captain_mix(ME, next, mix).unwrap();
    let mut w = reload(&w);
    advance(&mut w, ticks);
    assert_eq!(w.captain_controller(soldier_id), Some(next));
    assert_eq!(w.captain_status(next).unwrap().mix, mix);
}

#[test]
fn a_replacements_detour_does_not_redirect_his_new_companies() {
    let (mut w, castle) = setup();
    let man = soldier(&mut w, UnitKind::Militia, 146, 104);
    let old = soldier(&mut w, UnitKind::Captain, 147, 106);
    w.kill_unit(w.lookup[&old]);
    w.issue_train(ME, castle, UnitKind::Captain).unwrap();
    let ticks = 60 * w.config.tick_hz;
    advance(&mut w, ticks + 80);
    let next = *w.economy.captains.armies.keys().next().unwrap();
    assert!(w.awaiting_captain(next));
    let waiting = w.unit(man).unwrap().position;
    for (point, queued) in [(at(110, 110), false), (at(118, 110), true)] {
        w.issue_player_formation_move(ME, &[next], aoe_core::Formation::Line, point, queued, true)
            .unwrap();
    }
    assert!(w.movement_order(next).is_some());
    assert!(w.owner_captain_waypoints(next).is_none());
    let mut w = reload(&w);
    advance(&mut w, 2 * ticks);
    assert_eq!(w.captain_controller(man), Some(next));
    assert!(w.owner_captain_waypoints(next).is_none());
    assert_eq!(w.unit(man).unwrap().position, waiting);
    w.issue_captain_pacify(ME, next, at(175, 104)).unwrap();
    advance(&mut w, 200);
    assert!(w.unit(man).unwrap().position.x > waiting.x);
}

#[test]
fn a_save_cut_keeps_only_the_surviving_companies_in_the_area() {
    let (mut w, castle) = setup();
    let man = soldier(&mut w, UnitKind::Militia, 146, 104);
    let worker = soldier(&mut w, UnitKind::Engineer, 138, 105);
    let old = soldier(&mut w, UnitKind::Captain, 147, 106);
    assert_eq!(w.captain_controller(worker), Some(old));
    w.kill_unit(w.lookup[&old]);
    w.issue_train(ME, castle, UnitKind::Captain).unwrap();
    let ticks = 60 * w.config.tick_hz;
    advance(&mut w, ticks + 80);
    let next = *w.economy.captains.armies.keys().next().unwrap();
    assert!(w.awaiting_captain(next));
    assert!(w.awaiting_captain(man));
    assert!(w.awaiting_captain(worker));

    let cut = |place| {
        let snapshot = w.snapshot([0; 32]).unwrap().cut(place);
        let mut restored = world();
        restored
            .restore_snapshot(&snapshot, [0; 32], &|| false)
            .unwrap();
        restored
    };
    let field = cut(TileRect::from_xywh(143, 100, 10, 10));
    assert!(field.awaiting_captain(man));
    assert!(!field.awaiting_captain(worker));
    assert_eq!(field.economy.captains.vacancies[&old].replacement, None);
    let town = cut(TileRect::from_xywh(40, 40, 80, 80));
    assert!(town.unit(next).is_some());
    assert!(!town.awaiting_captain(next));
    assert!(town.economy.captains.vacancies.is_empty());
}
