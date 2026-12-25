//! Office mode for idle villagers (issue 1524 W2 item 4): in a domain no
//! person watches, idle villagers take the domain's known offers in bulk
//! after one full search, without a map search each.

mod expedition;

use super::*;
use crate::HumanView;

/// Twenty villagers of a Steward's wood realm (`kingdom::wood_realm`); a person at seat 1 looks at the town when `watched`,
/// else far away. Resource searches over six visits, and the villagers then
/// cutting wood.
fn woodcutters(watched: bool) -> (usize, usize) {
    let (mut w, _, ids, node) = super::kingdom::wood_realm(20);
    w.set_human_seats(&[PlayerId(1)]);
    let region = if watched {
        aoe_core::TileRect::from_xywh(node.tile.x - 30, node.tile.y - 20, 80, 60)
    } else {
        aoe_core::TileRect::from_xywh(2_000, 2_000, 64, 36)
    };
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region,
        unit_zoom: true,
    }]);
    let mut searches = 0;
    for _ in 0..6 * STEWARD_RULES_PERIOD {
        w.advance();
        searches += w.steward_work().resource_searches;
    }
    let cutting = ids
        .iter()
        .filter(|&&id| w.gathering_kind(id) == Some(ResourceKind::Wood))
        .count();

    (searches, cutting)
}

const STEWARD_RULES_PERIOD: u32 = crate::STEWARD_RULES.period_ticks as u32;

#[test]
fn an_unwatched_domain_employs_its_idle_villagers_without_a_search_each() {
    let (watched_searches, watched) = woodcutters(true);
    let (searches, cutting) = woodcutters(false);
    assert!(watched >= 10, "watched: {watched} cutting wood");
    assert!(
        cutting * 5 >= watched * 4,
        "unwatched {cutting} cutting wood against watched {watched}"
    );
    assert!(
        searches * 2 <= watched_searches,
        "searches: unwatched {searches} against watched {watched_searches}"
    );
}

#[test]
fn ai_woodcutters_in_a_new_distant_town_work_without_a_walking_field() {
    let (mut w, steward, ids, _) = super::kingdom::wood_realm(20);
    let tc = w.steward_town_center(steward).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(2000, 2000, 64, 36),
        unit_zoom: true,
    }]);
    w.set_steward_town_center(steward, None);
    w.set_steward_town_center(steward, Some(tc));
    let before = w.route_metrics.radial_visits;
    for _ in 0..6 * STEWARD_RULES_PERIOD {
        w.advance();
    }
    let cutting = ids
        .iter()
        .filter(|&&id| w.gathering_kind(id) == Some(ResourceKind::Wood))
        .count();
    assert!(w.route_metrics.radial_visits > before);
    assert!(
        cutting >= 10,
        "{cutting} cutting, status {:?}",
        w.steward_status(steward)
    );
}

#[test]
fn arrival_reopens_an_unwatched_town_before_its_next_audit() {
    let (mut w, steward, _, node) = super::kingdom::wood_realm(4);
    let tc = w.steward_town_center(steward).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(2000, 2000, 64, 36),
        unit_zoom: true,
    }]);
    w.set_steward_town_center(steward, None);
    w.set_steward_town_center(steward, Some(tc));
    for _ in 0..4 * STEWARD_RULES_PERIOD {
        w.advance();
        if w.route_metrics.town_recesses > 0 {
            break;
        }
    }
    let audit = w.economy.steward_homes[&steward].visit_by;
    assert!(audit > w.tick.0 + 2 * u64::from(STEWARD_RULES_PERIOD));
    let before = w.route_metrics.town_recalls;
    let worker = super::kingdom::workers_near(&mut w, node.tile, 1)[0];
    for _ in 0..2 * STEWARD_RULES_PERIOD {
        w.advance();
        if w.gathering_kind(worker).is_some() {
            break;
        }
    }
    assert!(w.route_metrics.town_recalls > before);
    assert_eq!(w.gathering_kind(worker), Some(ResourceKind::Wood));
    assert!(w.tick.0 < audit);
}

/// A town nobody watches laid one foundation in half a minute, a watched one in 3 s (#2578).
#[test]
fn an_unseen_town_that_is_still_building_meets_again_within_seconds() {
    let (mut w, center, steward) = super::manager::active();
    for index in 0..25 {
        let tile = TileCoord::new(120 + 2 * (index % 5), 120 + 2 * (index / 5));
        let at = WorldPosition::from_tile_center(tile).unwrap();
        w.spawn_villager(PlayerId(0), at).unwrap();
    }
    w.set_human_seats(&[PlayerId(1)]);
    w.set_steward_town_center(steward, None);
    w.set_steward_town_center(steward, Some(center));
    let short = w.config().ticks(crate::STEWARD_RULES.full_visit_ticks);
    let mut houses = 0;
    let (mut back_soon, mut rests) = (false, false);
    for _ in 0..180 * w.config().tick_hz {
        w.advance();
        let laid = w
            .player_buildings_of(PlayerId(0), BuildingKind::House)
            .count();
        let next = w.economy.steward_homes[&steward].council_at;
        if laid > houses {
            houses = laid;
            // The Steward is gone until then: a meeting set this date.
            back_soon = next > w.tick.0 && next <= w.tick.0 + short;
            assert!(back_soon, "next meeting at {next}, now {}", w.tick.0);
        }
        rests |= next > w.tick.0 + 2 * short;
    }
    assert!(back_soon, "no house was laid");
    assert!(rests, "a settled town keeps its long pause");
}

#[test]
fn the_next_woodcutter_takes_a_post_without_another_full_meeting() {
    let (mut w, steward, _, node) = super::kingdom::wood_realm(4);
    let tc = w.steward_town_center(steward).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_steward_town_center(steward, None);
    w.set_steward_town_center(steward, Some(tc));
    for _ in 0..4 * STEWARD_RULES_PERIOD {
        w.advance();
        if w.route_metrics.town_recesses > 0 {
            break;
        }
    }
    let audit = w.economy.steward_homes[&steward].visit_by;
    let before = w.route_metrics.hired_workers;
    let worker = super::kingdom::workers_near(&mut w, node.tile, 1)[0];
    for _ in 0..2 * STEWARD_RULES_PERIOD {
        w.advance();
        if w.gathering_kind(worker).is_some() {
            break;
        }
    }
    assert_eq!(w.gathering_kind(worker), Some(ResourceKind::Wood));
    assert_eq!(w.steward_controller(worker), Some(steward));
    assert!(w.route_metrics.hired_workers > before);
    assert_eq!(w.economy.steward_homes[&steward].visit_by, audit);
}

#[test]
fn distant_neighbours_share_resource_survey_only_until_someone_looks() {
    fn run(watched: bool) -> u64 {
        let (mut w, tc) = setup();
        let steward = trained(&mut w, tc);
        w.set_human_seats(&[PlayerId(1)]);
        if watched {
            w.set_human_views(&[HumanView {
                player: PlayerId(1),
                region: aoe_core::TileRect::from_xywh(70, 70, 60, 60),
                unit_zoom: true,
            }]);
        }
        for y in 96..100 {
            for x in 96..100 {
                w.spawn_kind(
                    PlayerId(0),
                    UnitKind::Villager,
                    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap(),
                )
                .unwrap();
            }
        }
        w.issue_garrison(PlayerId(0), steward, tc).unwrap();
        w.economy.players.get_mut(&PlayerId(0)).unwrap().stockpile = Stockpile::default();
        advance(&mut w, STEWARD_RULES_PERIOD * 3);
        w.route_metrics.shared_prospects
    }
    assert_eq!(run(true), 0);
    assert!(run(false) > 0);
}

#[test]
fn a_new_farm_ends_a_neighbourhood_wait_even_if_the_last_search_failed() {
    let (mut w, tc) = setup();
    let steward = trained(&mut w, tc);
    w.set_human_seats(&[PlayerId(1)]);
    // Only the waiting crew can take the new plot. Remove the separate
    // starting crew near the other Town Center before issuing any jobs.
    let starters: Vec<_> = w
        .units()
        .filter(|u| u.kind == UnitKind::Villager)
        .map(|u| u.id)
        .collect();
    for id in starters {
        w.kill_unit(w.lookup[&id]);
        w.remove_unit(id);
    }
    let mut ids = Vec::new();
    for y in 96..100 {
        for x in 96..100 {
            ids.push(
                w.spawn_kind(
                    PlayerId(0),
                    UnitKind::Villager,
                    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap(),
                )
                .unwrap(),
            );
        }
    }
    w.issue_garrison(PlayerId(0), steward, tc).unwrap();
    w.economy.players.get_mut(&PlayerId(0)).unwrap().stockpile = Stockpile::default();
    advance(&mut w, STEWARD_RULES_PERIOD * 6);
    assert!(w.route_metrics.shared_retries > 0);
    let farm = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Farm,
            aoe_core::TileRect::from_xywh(104, 96, 3, 3),
            true,
        )
        .unwrap();
    advance(&mut w, STEWARD_RULES_PERIOD * 16);
    let job = crate::game_world::economy::WorkTarget::Farm(farm);
    assert_eq!(w.economy.gatherers.count_target(job), 1);
    assert_eq!(
        ids.iter()
            .filter(|&&id| w.economy.gatherers.occupied(job, id) == 0)
            .count(),
        1
    );
}

#[test]
fn the_first_ai_job_board_opens_early_in_view_and_within_eight_seconds_unseen() {
    fn town() -> (GameWorld, EntityId, EntityId) {
        let (mut w, tc) = setup();
        let owner = PlayerId(0);
        w.set_human_seats(&[PlayerId(1)]);
        w.set_diplomacy_ai_seats(&[owner]);
        w.stagger_steward_looks(w.tick.0);
        let id = (0..12)
            .find_map(|_| {
                let id = w
                    .spawn_kind(
                        owner,
                        UnitKind::Steward,
                        WorldPosition::from_tile_center(TileCoord::new(89, 91)).unwrap(),
                    )
                    .unwrap();
                if w.economy
                    .walking
                    .opens_later(w.tick.0 + 1, w.config.tick_hz, id)
                {
                    Some(id)
                } else {
                    w.remove_unit(id);
                    None
                }
            })
            .expect("a later opening");
        w.issue_garrison(owner, id, tc).unwrap();
        w.advance_garrisons(&mut Vec::new());
        assert_eq!(w.steward_town_center(id), Some(tc));
        let worker = w
            .spawn_villager(
                owner,
                WorldPosition::from_tile_center(TileCoord::new(96, 96)).unwrap(),
            )
            .unwrap();
        assert!(!w.steward_wants_visit(id));
        (w, id, worker)
    }
    let (mut w, id, _) = town();
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(89, 89, 9, 9),
        unit_zoom: true,
    }]);
    assert!(w.steward_wants_visit(id));
    let (mut other, steward, worker) = town();
    for _ in 0..8 * other.config.tick_hz {
        other.advance();
        if other.economy.steward_homes[&steward].visit_by != 0 {
            break;
        }
    }
    assert!(other.economy.steward_homes[&steward].visit_by > 0);
    assert!(other.unit(worker).is_some());
}

// Offer changes reach the whole waiting crew before its next search.
#[test]
fn a_common_retry_ends_when_the_town_can_pay_for_a_field() {
    fn waiting() -> (GameWorld, EntityId) {
        let (mut w, tc) = setup();
        let owner = PlayerId(0);
        w.set_human_seats(&[PlayerId(1)]);
        w.set_diplomacy_ai_seats(&[owner]);
        let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
        let id = w.spawn_kind(owner, UnitKind::Steward, at(89, 91)).unwrap();
        w.issue_garrison(owner, id, tc).unwrap();
        w.advance_garrisons(&mut Vec::new());
        let stock = &mut w.economy.players.get_mut(&owner).unwrap().stockpile;
        stock.wood = 0;
        stock.food = 0;
        for x in 96..104 {
            w.spawn_villager(owner, at(x, 95)).unwrap();
        }
        let hz = w.config.tick_hz;
        for _ in 0..3 * hz {
            w.advance();
            if w.route_metrics.labour_waits > 0 {
                break;
            }
        }
        assert!(w.route_metrics.labour_waits >= 8);
        assert!(w.economy.steward_homes[&id].visit_by > w.tick.0 + 3 * u64::from(hz));
        assert!(!w.steward_wants_visit(id));
        (w, id)
    }
    let seat = PlayerId(0);
    let (mut w, id) = waiting();
    let cost = BuildingKind::Farm.rules().cost.wood;
    w.economy.players.get_mut(&seat).unwrap().stockpile.wood = cost - 1;
    assert!(!w.steward_wants_visit(id));
    w.economy.players.get_mut(&seat).unwrap().stockpile.wood = cost;
    assert!(w.steward_wants_visit(id));
    let deadline = w.economy.steward_homes[&id].visit_by;
    for _ in 0..2 * w.config.tick_hz {
        w.advance();
    }
    assert!(w.tick.0 < deadline);
    assert!(w.route_metrics.labour_rounds > 0);
    assert!(w.route_metrics.labour_wakes > 0);
    let (mut w, id) = waiting();
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(89, 89, 16, 12),
        unit_zoom: true,
    }]);
    assert!(w.steward_wants_visit(id));
    let (mut w, id) = waiting();
    w.insert_building(
        seat,
        BuildingKind::Farm,
        aoe_core::TileRect::from_xywh(95, 99, 3, 3),
        true,
    )
    .unwrap();
    assert!(w.steward_wants_visit(id));
    let (mut w, _) = waiting();
    let window = 10 * w.config.tick_hz;
    advance(&mut w, window);
    assert!(w.route_metrics.labour_rounds > 0);
}

#[derive(Debug, Default)]
struct Named(std::sync::Mutex<std::collections::BTreeSet<&'static str>>);
#[derive(Debug)]
struct Open;
impl aoe_map::NavigationSpan for Open {}
impl crate::PlanningProbe for Named {
    fn begin(&self) {}
    fn end(&self) {}
    fn movement_span(&self, name: &'static str) -> Option<Box<dyn aoe_map::NavigationSpan>> {
        self.0.lock().unwrap().insert(name);
        Some(Box::new(Open))
    }
}

#[test]
fn every_office_is_timed_and_the_timed_game_is_the_same_game() {
    let realm = || {
        let (mut w, _, _, _) = super::kingdom::wood_realm(4);
        w.set_human_seats(&[PlayerId(1)]);
        w
    };
    let (mut plain, mut timed) = (realm(), realm());
    let probe = std::sync::Arc::new(Named::default());
    timed.set_planning_probe(probe.clone());
    for _ in 0..4 * STEWARD_RULES_PERIOD {
        assert_eq!(plain.advance(), timed.advance());
    }
    assert_eq!(plain.canonical_hash(), timed.canonical_hash());
    let names = probe.0.lock().unwrap();
    for part in [
        "generals_look",
        "office_safety",
        "vassals",
        "send_builders",
        "generals_act",
        "stewards",
        "other_offices",
        "steward_hires",
        "steward_prepare",
        "steward_apply_view",
        "steward_strays",
        "steward_due",
        "steward_queues",
        "steward_publish",
    ] {
        assert!(names.contains(part), "{part} is not timed");
        assert!(crate::STEWARD_SPANS.contains(&part), "{part} is not listed");
    }
    for part in crate::COLUMN_SPANS {
        assert!(names.contains(part), "{part} is not timed");
    }
}

#[test]
fn a_steward_counts_its_full_searches_and_the_orders_the_game_refused() {
    let (mut w, _, ids, _) = super::kingdom::wood_realm(4);
    let (mut orders, mut sent) = (0, 0);
    let mut refused = 0;
    let mut play = |w: &mut GameWorld| {
        for _ in 0..4 * STEWARD_RULES_PERIOD {
            w.advance();
            orders += w.steward_work().orders as u64;
            let kinds = w.steward_work().errands;
            sent += kinds.iter().map(|k| k[0] as u64).sum::<u64>();
            refused += kinds.iter().map(|k| k[1] as u64).sum::<u64>();
        }
    };
    play(&mut w);
    let worker = ids
        .into_iter()
        .find(|id| {
            w.gathering_kind(*id) == Some(ResourceKind::Wood) && !w.unit(*id).unwrap().moving
        })
        .expect("a villager at work");
    let refusals =
        |w: &GameWorld| -> u64 { w.route_metrics.steward_errands.iter().map(|k| k[1]).sum() };
    let (searches, before) = (w.route_metrics.job_searches, refusals(&w));
    let spent = w.counters()["steward_gather_spent"];
    let town = w.steward_controller(worker);
    assert!(town.is_some());
    assert!(searches > 0);
    // The tree it is to go back to is cut down meanwhile, with those around it.
    let automatic = std::mem::replace(&mut w.economy.stewards.automatic, true);
    w.steward_hold_job(worker);
    w.economy.stewards.automatic = automatic;
    assert!(w.steward_has_held_job(worker));
    w.economy.gatherers.remove(&worker);
    let index = w.lookup[&worker];
    w.units[index].state.task = crate::UnitTask::Idle;
    // A load would be delivered first.
    w.units[index].state.carried = None;
    let at = w.unit(worker).unwrap().position.tile_floor();
    while let Some(tree) = w.nearest_resource(at, ResourceKind::Wood, 4, None) {
        let left = w.resource_remaining(tree.id).unwrap();
        w.deplete_resource(tree.id, left).unwrap();
    }
    play(&mut w);
    assert!(w.route_metrics.job_searches > searches);
    assert!(refusals(&w) > before);
    assert!(w.counters()["steward_gather_spent"] > spent);
    assert_eq!(sent, orders);
    assert_eq!(refusals(&w), refused);
    let gather: u64 = w.route_metrics.gather_refusals.iter().sum();
    assert!(gather <= w.counters()["steward_refused_gather"]);
    // The same villager sent to the same missing tree again is a repeat.
    let player = w.unit(worker).unwrap().player;
    for repeats in [0, 1] {
        let before = w.route_metrics.gather_repeats;
        w.economy.stewards.ordering = town;
        assert!(w.issue_gather(player, worker, u64::MAX).is_err());
        w.economy.stewards.ordering = None;
        assert_eq!(w.route_metrics.gather_repeats - before, repeats);
    }
    assert!(w.route_metrics.job_misses <= w.route_metrics.job_searches);
}
