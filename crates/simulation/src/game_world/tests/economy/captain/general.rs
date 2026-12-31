use super::*;
use crate::{ArmyDispatch, GeneralMind, GeneralPlan, GeneralView};
use aoe_core::{ArmyState, Formation, GeneralOrder};
use std::sync::Arc;
const ME: PlayerId = PlayerId(0);

fn reload(w: &GameWorld) -> GameWorld {
    let (restored, report) = crate::game_world::tests::snapshot_roundtrip::roundtrip(w, world());
    assert_eq!((report.units_lost, report.buildings_lost), (0, 0));
    restored
}

#[test]
fn general_has_a_different_hero_of_the_same_arm_in_every_realm() {
    use crate::civilisation::{Catalogue, CivilisationRules};
    for &(civ, _, _) in aoe_core::CIV_TITLES {
        let mut rules = CivilisationRules::new(1);
        rules.set_name(civ.into());
        let roster = Catalogue(Some(&rules));
        let c = roster.unit(UnitKind::Captain).unwrap();
        let g = roster.unit(UnitKind::General).unwrap();
        assert_ne!(g.portrait, c.portrait, "{civ}");
        assert_eq!(g.portrait, aoe_core::manager_art_unit(civ, "General"));
        assert_eq!(g.dat_class, c.dat_class);
        assert_eq!(g.combat.attack_kind, c.combat.attack_kind);
        assert_eq!(g.combat.range, c.combat.range);
        assert_eq!(g.combat.speed_hundredths, c.combat.speed_hundredths);
        assert_eq!(g.age, Age::Castle);
        assert_eq!(g.sites, c.sites);
    }
}

#[test]
fn castle_charges_the_full_price_and_only_ten_armies_can_join() {
    let (mut w, castle) = setup();
    let before = w.player_economy(ME).unwrap().stockpile;
    w.issue_train(ME, castle, UnitKind::General).unwrap();
    let after = w.player_economy(ME).unwrap().stockpile;
    assert_eq!(
        (before.food - after.food, before.gold - after.gold),
        (2000, 2000)
    );
    let ids: Vec<_> = (0..11)
        .map(|i| soldier(&mut w, UnitKind::Captain, 96 + i, 100))
        .collect();
    let g = soldier(&mut w, UnitKind::General, 101, 103);
    assert_eq!(
        w.general_status(g).unwrap().armies.iter().flatten().count(),
        10
    );
    assert!(ids[..10].iter().all(|&id| w.general_of(id) == Some(g)));
    assert_eq!(w.general_of(ids[10]), None);
    let order = GeneralOrder::Form {
        captains: 11,
        gather: at(135, 102),
    };
    assert!(w.issue_general_order(ME, g, order).is_err());
    let other = soldier(&mut w, UnitKind::General, 101, 104);
    assert_eq!(w.general_of(ids[10]), Some(other));
}

#[test]
fn reserve_cancellation_and_restore_keep_just_one_paid_place() {
    let (mut w, castle) = setup();
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    let order = GeneralOrder::Form {
        captains: 1,
        gather: at(124, 100),
    };
    w.issue_manager_reserve(ME, None).unwrap();
    w.issue_general_order(ME, g, order).unwrap();
    advance(&mut w, 40);
    assert!(w.building(castle).unwrap().production_queue.is_empty());
    w.issue_manager_reserve(ME, Some(0)).unwrap();
    advance(&mut w, 40);
    assert_eq!(w.general_status(g).unwrap().queued, 1);
    w.cancel_production_head_for_test(ME, castle).unwrap();
    assert_eq!(w.general_status(g).unwrap().queued, 0);
    advance(&mut w, 40);
    let mut w = reload(&w);
    assert_eq!(w.general_status(g).unwrap().order, Some(order));
    assert_eq!(w.general_status(g).unwrap().queued, 1);
    // The commission is already paid. Close the reserve before graduation
    // so the new Captain cannot place his own orders for troops.
    w.issue_manager_reserve(ME, None).unwrap();
    let ticks = 61 * u32::from(w.config.tick_hz);
    advance(&mut w, ticks);
    let status = w.general_status(g).unwrap();
    assert_eq!(status.queued, 0);
    let captain = status.armies[0].unwrap().captain;
    assert_eq!(w.general_of(captain), Some(g));
    assert!(w.building(castle).unwrap().production_queue.is_empty());
}

#[test]
fn a_replacement_walks_to_the_right_company_and_the_general_can_die_on_the_way() {
    let (mut w, castle) = setup();
    let man = soldier(&mut w, UnitKind::Militia, 145, 100);
    let old = soldier(&mut w, UnitKind::Captain, 146, 101);
    let g = soldier(&mut w, UnitKind::General, 147, 102);
    w.issue_general_order(
        ME,
        g,
        GeneralOrder::Form {
            captains: 1,
            gather: at(148, 100),
        },
    )
    .unwrap();
    w.kill_unit(w.lookup[&old]);
    assert!(w.awaiting_captain(man));
    advance(&mut w, 40);
    let head = w.building(castle).unwrap().production_queue[0];
    assert_eq!((head.paid.food, head.paid.gold), (800, 800));
    let mut w = reload(&w);
    advance(&mut w, head.total_ticks as u32 + 10);
    let replacement = w.general_status(g).unwrap().armies[0].unwrap();
    assert_eq!(replacement.state, ArmyState::Joining);
    assert_eq!(w.captain_controller(man), None);
    assert!(w.unit(replacement.captain).unwrap().position.tile_floor().x < 110);
    w.kill_unit(w.lookup[&g]);
    assert_eq!(w.general_of(replacement.captain), None);
    advance(&mut w, 1300);
    assert_eq!(w.captain_controller(man), Some(replacement.captain));
}

#[test]
fn three_armies_keep_their_orders_after_loss_and_replay_at_each_worker_count() {
    let play = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let (mut w, _) = setup();
                let mut ids = Vec::new();
                for y in [100, 106, 112] {
                    ids.push(soldier(&mut w, UnitKind::Militia, 104, y));
                    ids.push(soldier(&mut w, UnitKind::Captain, 105, y));
                }
                let g = soldier(&mut w, UnitKind::General, 100, 105);
                ids.push(g);
                w.issue_player_formation_move(
                    ME,
                    &ids,
                    Formation::Line,
                    at(145, 106),
                    false,
                    false,
                )
                .unwrap();
                advance(&mut w, 45);
                assert_eq!(w.captain_detached_count(), 0);
                assert_eq!(w.counters()["general_dispatches"], 3);
                for &id in &[ids[1], ids[3], ids[5]] {
                    assert!(w.owner_captain_waypoints(id).is_some());
                }
                w.kill_unit(w.lookup[&g]);
                assert!(w.general_status(g).is_none());
                advance(&mut w, 250);
                for &id in &ids[..6] {
                    assert!(w.unit(id).unwrap().position.tile_floor().x > 105);
                }
                w.canonical_hash()
            })
    };
    assert_eq!(play(1), play(4));
}

#[derive(Debug)]
struct Interloper(EntityId);
impl GeneralMind for Interloper {
    fn command(&self, view: &GeneralView) -> GeneralPlan {
        let mut plan = GeneralPlan::default();
        for captain in std::iter::once(self.0).chain(view.captains.iter().map(|a| a.army.captain)) {
            plan.orders.push(ArmyDispatch {
                captain,
                destination: at(140, 90),
            });
        }
        plan
    }
}

#[test]
fn a_mind_cannot_supersede_the_player_or_take_someone_elses_army() {
    let (mut w, _) = setup();
    let captain = soldier(&mut w, UnitKind::Captain, 104, 101);
    let other = soldier(&mut w, UnitKind::Captain, 180, 180);
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    w.set_general_mind(ME, Arc::new(Interloper(other)));
    w.issue_captain_pacify(ME, captain, at(106, 145)).unwrap();
    let original = w.owner_captain_waypoints(captain).unwrap();
    w.issue_general_order(ME, g, GeneralOrder::Move(at(150, 90)))
        .unwrap();
    advance(&mut w, 40);
    assert_eq!(w.owner_captain_waypoints(captain), Some(original));
    assert_eq!(w.owner_captain_waypoints(other), None);
    assert_eq!(
        w.general_status(g).unwrap().armies[0].unwrap().state,
        ArmyState::PlayerOrder
    );
    w.issue_stop(ME, captain).unwrap();
    advance(&mut w, 40);
    assert!(w.owner_captain_waypoints(captain).is_some());
}

#[test]
fn defeat_requires_a_known_hostile_realm() {
    let (mut w, _) = setup();
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    let foe = PlayerId(1);
    w.set_fog_disabled(false);
    w.initialize_village(foe, TileCoord::new(190, 190)).unwrap();
    assert!(
        w.issue_general_order(ME, g, GeneralOrder::Defeat(foe))
            .is_err()
    );
    assert!(
        w.issue_general_order(ME, g, GeneralOrder::Defeat(ME))
            .is_err()
    );
    w.introduce(ME, foe);
    w.issue_general_order(ME, g, GeneralOrder::Defeat(foe))
        .unwrap();
    assert_eq!(
        w.general_status(g).unwrap().order,
        Some(GeneralOrder::Defeat(foe))
    );
}

#[test]
fn the_search_does_not_depend_on_the_location_of_an_unseen_village() {
    fn search(x: i32) -> Vec<crate::MovementWaypoint> {
        let (mut w, _) = setup();
        w.set_fog_disabled(false);
        let foe = PlayerId(1);
        // The sweep is staggered by General id. Generate the variable-size
        // enemy settlement after the two officers so their ids stay fixed.
        let c = soldier(&mut w, UnitKind::Captain, 100, 103);
        let g = soldier(&mut w, UnitKind::General, 100, 100);
        w.initialize_village(foe, TileCoord::new(x, 190)).unwrap();
        w.introduce(ME, foe);
        assert!(w.remembered_land_buildings(ME).all(|b| b.player != foe));
        w.issue_general_order(ME, g, GeneralOrder::Defeat(foe))
            .unwrap();
        let hz = u32::from(w.config.tick_hz);
        advance(&mut w, hz + 1);
        w.owner_captain_waypoints(c).unwrap()
    }
    assert_eq!(search(175), search(210));
}

#[test]
fn losing_a_soldier_updates_the_generals_panel_without_a_new_order() {
    let (mut w, _) = setup();
    let man = soldier(&mut w, UnitKind::Militia, 102, 102);
    let captain = soldier(&mut w, UnitKind::Captain, 100, 103);
    let general = soldier(&mut w, UnitKind::General, 100, 100);
    w.publish_unit_changes(&[]);
    let count = w.general_status(general).unwrap().armies[0]
        .unwrap()
        .soldiers;
    w.kill_unit(w.lookup[&man]);
    w.publish_unit_changes(&[]);
    assert!(w.unit_changes().contains(&captain));
    assert!(w.unit_changes().contains(&general));
    assert_eq!(
        w.general_status(general).unwrap().armies[0]
            .unwrap()
            .soldiers,
        count - 1
    );
}

#[test]
fn a_campaign_follows_a_known_enemy_and_survives_a_save() {
    let (mut w, _) = setup();
    w.set_fog_disabled(true);
    let foe = PlayerId(1);
    w.initialize_village(foe, TileCoord::new(155, 102)).unwrap();
    let man = soldier(&mut w, UnitKind::Knight, 102, 102);
    let c = soldier(&mut w, UnitKind::Captain, 100, 103);
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    let order = GeneralOrder::Defeat(foe);
    w.issue_general_order(ME, g, order).unwrap();
    advance(&mut w, 45);
    let route = w.owner_captain_waypoints(c).unwrap();
    assert!(route[0].position.tile_floor().x >= 150);
    let mut w = reload(&w);
    assert_eq!(w.owner_captain_waypoints(c), Some(route));
    assert_eq!(w.general_status(g).unwrap().order, Some(order));
    advance(&mut w, 280);
    assert!(w.unit(man).unwrap().position.tile_floor().x > 105);
    assert_eq!(w.general_of(c), Some(g));
}

#[test]
fn reducing_the_target_releases_paid_captains_without_refunding_or_stealing_them() {
    let (mut w, castle) = setup();
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    let form = |captains| GeneralOrder::Form {
        captains,
        gather: at(130, 100),
    };
    w.issue_general_order(ME, g, form(1)).unwrap();
    advance(&mut w, 30);
    let head = w.building(castle).unwrap().production_queue[0];
    assert_eq!(w.general_status(g).unwrap().queued, 1);
    w.issue_general_order(ME, g, form(0)).unwrap();
    assert_eq!(w.general_status(g).unwrap().queued, 0);
    assert_eq!(w.general_status(g).unwrap().released, 1);
    assert_eq!(w.building(castle).unwrap().production_queue[0].id, head.id);
    advance(&mut w, head.total_ticks as u32 + 20);
    let c = w
        .player_units(ME)
        .find(|u| u.kind == UnitKind::Captain)
        .unwrap();
    assert_eq!(w.general_of(c.id), None);
    assert!(w.general_status(g).unwrap().armies[0].is_none());
}

#[test]
fn blocked_points_do_not_cancel_a_march_and_stop_holds_one_army() {
    let (mut w, _) = setup();
    let captain = soldier(&mut w, UnitKind::Captain, 100, 103);
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    let order = GeneralOrder::Move(at(160, 105));
    w.issue_general_order(ME, g, order).unwrap();
    advance(&mut w, 40);
    let route = w.owner_captain_waypoints(captain).unwrap();
    let blocked = at(10, 10); // House
    for bad in [
        GeneralOrder::Move(blocked),
        GeneralOrder::Form {
            captains: 0,
            gather: blocked,
        },
    ] {
        assert!(w.issue_general_order(ME, g, bad).is_err());
        assert_eq!(w.general_status(g).unwrap().order, Some(order));
        assert_eq!(w.owner_captain_waypoints(captain), Some(route.clone()));
    }
    w.issue_stop(ME, captain).unwrap();
    let mut w = reload(&w);
    advance(&mut w, 40);
    assert_eq!(w.owner_captain_waypoints(captain), None);
    assert_eq!(
        w.general_status(g).unwrap().armies[0].unwrap().state,
        ArmyState::PlayerOrder
    );
    w.issue_general_order(ME, g, order).unwrap();
    advance(&mut w, 40);
    assert_eq!(w.owner_captain_waypoints(captain), Some(route));
}

#[test]
fn defeat_search_moves_past_a_blocked_first_point() {
    let (mut w, _) = setup();
    w.set_fog_disabled(false);
    let foe = PlayerId(1);
    let captain = soldier(&mut w, UnitKind::Captain, 100, 103);
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    w.initialize_village(foe, TileCoord::new(210, 190)).unwrap();
    w.introduce(ME, foe);
    w.issue_general_order(ME, g, GeneralOrder::Defeat(foe))
        .unwrap();
    let hz = u32::from(w.config.tick_hz);
    let mut clear = reload(&w);
    advance(&mut clear, hz);
    let first = clear.owner_captain_waypoints(captain).unwrap()[0]
        .position
        .tile_floor();
    w.insert_building(
        ME,
        BuildingKind::House,
        TileRect::from_xywh(first.x, first.y, 2, 2),
        true,
    )
    .unwrap();
    advance(&mut w, hz);
    assert_eq!(w.owner_captain_waypoints(captain), None);
    advance(&mut w, 3 * hz);
    assert_ne!(
        w.owner_captain_waypoints(captain).unwrap()[0]
            .position
            .tile_floor(),
        first
    );
}

#[test]
fn nearby_contact_drift_keeps_a_marching_army_on_its_route() {
    let (mut w, _) = setup();
    let c = soldier(&mut w, UnitKind::Captain, 100, 103);
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    let mut army = w.general_status(g).unwrap().armies[0].unwrap();
    army.state = ArmyState::Marching;
    let mut view = GeneralView {
        general: g,
        position: at(100, 100),
        order: GeneralOrder::Defeat(PlayerId(1)),
        captains: vec![crate::ArmyReportView {
            army,
            position: at(100, 103),
            report: None,
            bridge: None,
            last_order: Some(at(160, 105)),
        }],
        contact: Some(at(162, 105)),
        search: at(180, 90),
        barracks_nearby: true,
    };
    assert!(crate::TodaysGeneral.command(&view).orders.is_empty());
    view.contact = Some(at(190, 105));
    assert_eq!(crate::TodaysGeneral.command(&view).orders[0].captain, c);
}

#[test]
fn a_hand_trained_captain_can_replace_a_loss_with_the_reserve_closed() {
    let (mut w, castle) = setup();
    let man = soldier(&mut w, UnitKind::Militia, 145, 100);
    let old = soldier(&mut w, UnitKind::Captain, 146, 101);
    let g = soldier(&mut w, UnitKind::General, 147, 102);
    w.issue_manager_reserve(ME, None).unwrap();
    w.issue_general_order(
        ME,
        g,
        GeneralOrder::Form {
            captains: 1,
            gather: at(148, 100),
        },
    )
    .unwrap();
    w.kill_unit(w.lookup[&old]);
    w.issue_train(ME, castle, UnitKind::Captain).unwrap();
    let ticks = w.building(castle).unwrap().production_queue[0].total_ticks as u32;
    advance(&mut w, ticks + 10);
    let replacement = w.general_status(g).unwrap().armies[0].unwrap();
    assert_eq!(replacement.state, ArmyState::Joining);
    advance(&mut w, 1300);
    assert_eq!(w.captain_controller(man), Some(replacement.captain));
}

#[test]
fn restoring_keeps_the_installed_mind_and_counts_a_prepaid_place_again() {
    let (mut w, castle) = setup();
    let g = soldier(&mut w, UnitKind::General, 100, 100);
    let form = |captains| GeneralOrder::Form {
        captains,
        gather: at(124, 101),
    };
    w.issue_general_order(ME, g, form(1)).unwrap();
    advance(&mut w, 40);
    let head = w.building(castle).unwrap().production_queue[0];
    w.issue_general_order(ME, g, form(0)).unwrap();
    let mut fresh = world();
    fresh.set_general_mind(ME, Arc::new(Interloper(g)));
    let (mut w, _) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, fresh);
    w.issue_general_order(ME, g, form(1)).unwrap();
    assert_eq!(w.general_status(g).unwrap().queued, 1);
    assert_eq!(w.building(castle).unwrap().production_queue[0].id, head.id);
    advance(&mut w, head.total_ticks as u32 + 40);
    let captain = w.general_status(g).unwrap().armies[0].unwrap().captain;
    assert_eq!(
        w.owner_captain_waypoints(captain).unwrap()[0].position,
        at(140, 90)
    );
}

mod campaign;
