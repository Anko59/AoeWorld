//! Office mode for idle villagers (issue 1524 W2 item 4): in a domain no
//! person watches, idle villagers take the domain's known offers in bulk
//! after one full search, without a map search each.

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
fn an_unwatched_town_finds_work_past_its_depleted_ring_and_pays_for_travel() {
    fn run(watched: bool, food: u32) -> (u64, u64) {
        let (package, pages, water) = fixture::flat_fixture(false);
        let generator = package
            .generator_with_environment(pages.clone(), water.clone(), Vec::new(), Vec::new())
            .unwrap();
        let mut w =
            GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new()).unwrap();
        let seat = PlayerId(0);
        // No natural resources left inside the town. Only three starting
        // trees, all outside both a worker's search and the adjacent ring.
        for y in 0..8 {
            for x in 0..8 {
                for node in generator.chunk(x, y).unwrap().resources {
                    w.deplete_resource(node.id, node.initial_amount).unwrap();
                }
            }
        }
        let trees: Vec<_> = (146..157)
            .flat_map(|x| (124..137).map(move |y| TileCoord::new(x, y)))
            .filter(|&t| {
                generator.object_at(t).is_none() && generator.tile_at(t).is_some_and(|p| p.passable)
            })
            .step_by(4)
            .take(3)
            .map(|tile| aoe_map::ResourceNode::starting(tile, ResourceKind::Wood).unwrap())
            .collect();
        assert_eq!(trees.len(), 3);
        if let Terrain::Map { generator, overlay } = &mut w.terrain {
            for node in &trees {
                overlay.insert_starting_resource(generator, *node).unwrap();
            }
        }
        w.resource_chunks.get_mut().unwrap().clear();
        w.resource_collision_changed();
        let tc = w
            .insert_building(
                seat,
                BuildingKind::TownCenter,
                aoe_core::TileRect::from_xywh(122, 126, 4, 4),
                true,
            )
            .unwrap();
        let p = w.economy.players.get_mut(&seat).unwrap();
        p.age = Age::Castle;
        p.stockpile = Stockpile {
            food,
            wood: 0,
            stone: 10000,
            gold: 10000,
        };
        let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
        let workers: Vec<_> = (126..130)
            .map(|y| w.spawn_villager(seat, at(130, y)).unwrap())
            .collect();
        let steward = w.spawn_kind(seat, UnitKind::Steward, at(121, 126)).unwrap();
        w.set_human_seats(&[PlayerId(1)]);
        w.set_diplomacy_ai_seats(&[seat]);
        if watched {
            w.set_human_views(&[HumanView {
                player: PlayerId(1),
                region: aoe_core::TileRect::from_xywh(115, 110, 60, 44),
                unit_zoom: true,
            }]);
        }
        w.issue_garrison(seat, steward, tc).unwrap();
        w.advance_garrisons(&mut Vec::new());
        for _ in 0..2 * STEWARD_RULES_PERIOD {
            w.advance();
            if w.route_metrics.tree_hires > 0 {
                break;
            }
        }
        if !watched {
            assert!(
                w.route_metrics.tree_hires >= 2,
                "hired {} surveys {} refusals {} {:?}",
                w.route_metrics.tree_hires,
                w.route_metrics.wood_surveys,
                w.route_metrics.tree_refusals,
                w.steward_status(steward)
            );
            assert_eq!(w.player_economy(seat).unwrap().stockpile.wood, 0);
            let employed = workers
                .iter()
                .filter(|&&id| {
                    w.gather_tile(id)
                        .is_some_and(|t| trees.iter().any(|tree| tree.tile == t))
                        && w.steward_controller(id) == Some(steward)
                })
                .count();
            assert_eq!(employed as u64, w.route_metrics.tree_hires);
            assert!(
                trees
                    .iter()
                    .all(|n| w.resource_remaining(n.id) == Some(n.initial_amount))
            );
        }
        (w.route_metrics.wood_surveys, w.route_metrics.tree_hires)
    }
    assert_eq!(run(true, 10000), (0, 0));
    assert_eq!(run(false, 10000).0, 1);
    assert_eq!(run(false, 0).0, 1);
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
