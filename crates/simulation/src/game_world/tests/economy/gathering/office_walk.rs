//! Office mode, B2b (#1370): the walks of gatherers no person watches. Sent
//! to a forest, they wait beside their Town Center while the way there is
//! timed, then stand at its trees (#2529); a view arriving over them sends
//! them on from where they stand: nothing a person sees jumps.
use super::office_mode::{FAR, TOWN, VILLAGERS, camp_world, look};
use super::*;
use crate::game_world::economy::GOLD_MINERS_PER_TILE;

fn positions(w: &GameWorld, ids: &[EntityId]) -> Vec<WorldPosition> {
    ids.iter().map(|&id| w.unit(id).unwrap().position).collect()
}

#[test]
fn an_unwatched_villager_stands_at_its_tree_after_the_way_there_and_asks_for_no_route() {
    let (mut w, ids) = camp_world(16, false);
    let sent_from = positions(&w, &ids);
    let routes = w.route_scheduler_stats().metrics.orders;
    advance(&mut w, 100);
    assert_eq!(positions(&w, &ids), sent_from, "still on the way");
    for &id in &ids {
        let unit = w.unit(id).unwrap();
        assert_eq!(unit.task, UnitTask::Moving, "no axe swings here");
        assert_eq!(w.worker_activity(&unit), UnitTask::Moving, "not idle");
    }
    advance(&mut w, 2_900);
    for &id in &ids {
        assert!(w.at_work_position(id, w.gather_tile(id).unwrap()));
    }
    assert_eq!(w.route_scheduler_stats().metrics.orders, routes);
    assert!(w.player_economy(PlayerId(0)).unwrap().stockpile.wood > 0);
    for &id in &ids {
        assert_eq!(w.unit(id).unwrap().task, UnitTask::Gathering);
    }
}

#[test]
fn a_view_arriving_sends_parked_villagers_walking_at_once_without_a_jump() {
    let (mut w, ids) = camp_world(16, false);
    advance(&mut w, 50);
    look(&mut w, TOWN);
    let mut last = positions(&w, &ids);
    let mut walking = 0;
    for tick in 0..200 {
        w.advance();
        let now = positions(&w, &ids);
        for (before, after) in last.iter().zip(&now) {
            let step = (before.x - after.x).abs().max((before.y - after.y).abs());
            assert!(
                step <= aoe_core::FIXED_SUBUNITS_PER_TILE,
                "tick {tick}: a villager moved {step} subunits in one tick"
            );
        }
        if tick == 10 {
            walking = ids.iter().filter(|&&id| w.unit(id).unwrap().moving).count();
        }
        last = now;
    }
    assert!(
        walking * 4 >= ids.len() * 3,
        "{walking} of {} villagers walking 10 ticks after the view arrived",
        ids.len()
    );
    // Watched, they reach the forest and work it unit by unit.
    let mut reached = vec![false; ids.len()];
    for _ in 0..1_000 {
        w.advance();
        for (seen, &id) in reached.iter_mut().zip(&ids) {
            *seen |= w.unit(id).unwrap().position.tile_floor().x >= TOWN.x + 4 + 16 - 2;
        }
    }
    let at_work = reached.iter().filter(|&&r| r).count();
    assert!(
        at_work * 4 >= VILLAGERS as usize * 3,
        "{at_work} reached the forest"
    );
}

/// A view over the forest alone, not over the parked villagers beside their
/// Town Center 40 tiles away, still sends them to work: the forest shows its
/// workers arriving.
#[test]
fn a_view_over_the_work_site_alone_sends_its_parked_villagers_walking() {
    let (mut w, ids) = camp_world(40, false);
    advance(&mut w, 100);
    let parked = positions(&w, &ids);
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(TOWN.x + 40, TOWN.y - 20, 40, 40),
        unit_zoom: true,
    }]);
    advance(&mut w, 20);
    let walked = positions(&w, &ids)
        .iter()
        .zip(&parked)
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        walked * 4 >= ids.len() * 3,
        "{walked} of {} left their parking spot",
        ids.len()
    );
}

/// Gold banked over 3,000 ticks by 30 villagers sent to a mine of six gold
/// tiles 8 tiles from their Town Center, more than its edge has work spots
/// for, and the most of them that worked it at once while parked.
fn crowded_mine(watched: bool, shift: i32, pace: Option<u64>) -> (u32, usize, u64) {
    let mut w = crate::game_world::tests::far_orders::wide_world();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    w.set_unwatched_trips(true);
    if let Some(pace) = pace {
        w.seed_walk_pace(pace);
    }
    w.place_town_center(player, TOWN).unwrap();
    let tile = TileCoord::new(TOWN.x + 12, TOWN.y + 1);
    let mut nodes = Vec::new();
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1), (0, 2), (1, 2)] {
            let at = TileCoord::new(tile.x + dx, tile.y + dy);
            let node = ResourceNode::starting(at, ResourceKind::Gold).unwrap();
            overlay.insert_starting_resource(generator, node).unwrap();
            nodes.push(node);
        }
    }
    w.prepare_navigation(&|| false).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    look(&mut w, if watched { TOWN } else { FAR });
    let mut ids = Vec::new();
    // More villagers than the six tiles have spots, so the cap is what limits parking.
    let villagers = GOLD_MINERS_PER_TILE as u32 * 6 + 10;
    for n in 0..villagers {
        let at = TileCoord::new(
            TOWN.x + 4 + n as i32 % 5,
            TOWN.y - 6 + shift + n as i32 / 5 * 2,
        );
        let id = w
            .spawn_villager(player, WorldPosition::from_tile_center(at).unwrap())
            .unwrap();
        // Some refuse a full tile and stay idle, watched or not.
        let _ = w.issue_gather(player, id, nodes[n as usize % nodes.len()].id);
        ids.push(id);
    }
    let mut parked = 0;
    for _ in 0..3_000 {
        w.advance();
        let now = ids
            .iter()
            .filter(|&&id| {
                let unit = w.unit(id).unwrap();
                unit.task == UnitTask::Gathering && !unit.moving
            })
            .count();
        parked = parked.max(now);
    }
    (
        w.player_economy(player).unwrap().stockpile.gold,
        parked,
        w.walk_permille(player),
    )
}

/// A site holds the workers it has room for, parked or walking: the other
/// villagers sent there do not bank its gold from where they stand.
#[test]
fn a_crowded_site_parks_no_more_workers_than_it_has_spots() {
    // One crowded run is chaotic (a row of start offset moves a camp by a few
    // percent), so parity is judged on the mean of five starts at the same 20%
    // band. The unwatched camp is timed at the walk pace the watched run
    // measured, as in a real game (`walk_permille`): with no walkers of its
    // own it would take the open-ground guess, which a crowded mine is not.
    const STARTS: i32 = 5;
    let (mut watched, mut unwatched) = (0, 0);
    for shift in 0..STARTS {
        let (watched_gold, _, pace) = crowded_mine(true, shift, None);
        let (unwatched_gold, parked, _) = crowded_mine(false, shift, Some(pace));
        watched += watched_gold;
        unwatched += unwatched_gold;
        // Six gold tiles admit GOLD_MINERS_PER_TILE miners each; the rest are refused and idle.
        assert!(
            parked <= GOLD_MINERS_PER_TILE * 6,
            "{parked} miners parked on six gold tiles"
        );
    }
    assert!(watched > 0);
    let gap = (f64::from(unwatched) - f64::from(watched)) / f64::from(watched);
    // Five miners per tile: the watched and unwatched camps bank within the 20%
    // parity band over the mean of five starts.
    assert!(
        gap.abs() <= 0.20,
        "gold over {STARTS} starts: unwatched {unwatched} against watched {watched} ({:+.1}%)",
        gap * 100.0
    );
}

/// The honest reference for the unwatched economy: the same camp with every
/// villager really walking (a person watches it) against the timed trips of
/// unwatched villagers and against unwatched villagers made to walk
/// (`set_unwatched_trips(false)`). Prints the wood banked; run with
/// `--run-ignored all` and `--no-capture`.
#[test]
#[ignore = "prints the paired office-on against office-off comparison"]
fn office_on_against_office_off_wood_banked() {
    for distance in [4, 8, 16, 32] {
        let bank = |watched: bool, trips: bool| {
            let (mut w, _) = camp_world(distance, watched);
            w.set_unwatched_trips(trips);
            advance(&mut w, 6_000);
            (
                w.player_economy(PlayerId(0)).unwrap().stockpile.wood,
                w.walk_permille(PlayerId(0)),
            )
        };
        let (walking, pace) = bank(true, true);
        let (timed, timed_pace) = bank(false, true);
        let (unwatched_walking, _) = bank(false, false);
        eprintln!(
            "distance {distance}: watched {walking} (pace {pace}), timed {timed} \
             (pace {timed_pace}, {:+.1}%), unwatched walking {unwatched_walking}",
            100.0 * (f64::from(timed) - f64::from(walking)) / f64::from(walking.max(1))
        );
    }
}

/// Gold banked over 4,000 ticks and villagers working it at the end, with 16
/// villagers sent to one gold tile 24 tiles from their Town Center: walking,
/// each stands on the tile's edge only while it mines.
fn far_mine(watched: bool) -> (u32, usize) {
    let mut w = crate::game_world::tests::far_orders::wide_world();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    w.set_unwatched_trips(true);
    w.place_town_center(player, TOWN).unwrap();
    let node = ResourceNode::starting(TileCoord::new(TOWN.x + 24, TOWN.y + 1), ResourceKind::Gold)
        .unwrap();
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        overlay.insert_starting_resource(generator, node).unwrap();
    }
    w.prepare_navigation(&|| false).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    look(&mut w, if watched { TOWN } else { FAR });
    let ids: Vec<_> = (0..16)
        .map(|n| {
            let at = TileCoord::new(TOWN.x + 4 + n % 4, TOWN.y - 4 + n / 4 * 2);
            let id = w
                .spawn_villager(player, WorldPosition::from_tile_center(at).unwrap())
                .unwrap();
            let _ = w.issue_gather(player, id, node.id);
            id
        })
        .collect();
    advance(&mut w, 4_000);
    let parked = ids
        .iter()
        .filter(|&&id| {
            let unit = w.unit(id).unwrap();
            unit.task == UnitTask::Gathering && !unit.moving
        })
        .count();
    (w.player_economy(player).unwrap().stockpile.gold, parked)
}

/// A walking miner holds its spot at the tile's edge only while it mines;
/// the gold tile admits five miners (GOLD_MINERS_PER_TILE), so only five park
/// at once, and the gold matches the walking camp.
#[test]
fn parked_miners_are_capped_per_gold_tile() {
    let (watched, _) = far_mine(true);
    let (unwatched, parked) = far_mine(false);
    // One gold tile in this fixture: GOLD_MINERS_PER_TILE miners.
    assert_eq!(parked, GOLD_MINERS_PER_TILE, "parked miners");
    let gap = (f64::from(unwatched) - f64::from(watched)) / f64::from(watched);
    assert!(
        gap.abs() <= 0.15,
        "gold: unwatched {unwatched} against watched {watched} ({:+.1}%)",
        gap * 100.0
    );
}

/// The owner saw villagers mining with no mine near them (#2529).
#[test]
fn no_unwatched_worker_ever_plays_its_work_away_from_it() {
    let (mut w, ids) = camp_world(24, false);
    for _ in 0..3_000 {
        w.advance();
        for &id in &ids {
            let unit = w.unit(id).unwrap();
            if unit.task != UnitTask::Gathering {
                continue;
            }
            let tree = w.gather_tile(id).unwrap();
            assert!(
                w.at_work_position(id, tree),
                "tick {}: {:?} chops from {:?}, its tree is {tree:?}",
                w.tick.0,
                id,
                unit.position.tile_floor()
            );
        }
    }
    assert!(w.player_economy(PlayerId(0)).unwrap().stockpile.wood > 0);
}

#[path = "office_walk/arrival.rs"]
mod arrival;
