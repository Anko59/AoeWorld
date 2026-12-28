//! Office mode, first slices (#1370 B2a, B2b): a woodcutter no person
//! watches delivers at its trip rate and walks neither to work nor home. Like the 11-25 experiment (#978): 20 villagers
//! cut a forest 4, 8 or 16 tiles from their Town Center for 6,000 ticks,
//! once under a person's view and once out of it.
use super::*;
use crate::HumanView;
use crate::game_world::tests::far_orders::wide_world;

pub(super) const TOWN: TileCoord = TileCoord::new(200, 200);
pub(super) const VILLAGERS: i32 = 20;

/// 20 villagers ordered to a forest `distance` tiles east of their Town
/// Center, beside which they stand; a person at seat 1 looks at the camp
/// when `watched`, else far away.
pub(super) fn camp_world(distance: i32, watched: bool) -> (GameWorld, Vec<EntityId>) {
    let mut w = wide_world();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    w.set_unwatched_trips(true);
    w.place_town_center(player, TOWN).unwrap();
    let east = TOWN.x + 4 + distance;
    let mut trees = Vec::new();
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for x in east..east + 4 {
            for y in TOWN.y - 8..TOWN.y + 12 {
                let node =
                    ResourceNode::starting(TileCoord::new(x, y), ResourceKind::Wood).unwrap();
                overlay.insert_starting_resource(generator, node).unwrap();
                trees.push(node);
            }
        }
    }
    w.prepare_navigation(&|| false).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    look(&mut w, if watched { TOWN } else { FAR });
    let mut ids = Vec::new();
    for n in 0..VILLAGERS {
        let at = TileCoord::new(TOWN.x + 4 + n % 4, TOWN.y - 6 + n / 4 * 4);
        let id = w
            .spawn_villager(player, WorldPosition::from_tile_center(at).unwrap())
            .unwrap();
        // The first column is the forest edge facing the Town Center.
        let tree = trees[n as usize];
        w.issue_gather(player, id, tree.id).unwrap();
        ids.push(id);
    }
    (w, ids)
}

/// Far from the camp: nobody watches it.
pub(super) const FAR: TileCoord = TileCoord::new(2_000, 2_000);

/// The person at seat 1 looks at `at`, at unit zoom.
pub(super) fn look(w: &mut GameWorld, at: TileCoord) {
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(at.x - 16, at.y - 16, 64, 36),
        unit_zoom: true,
    }]);
}

/// Wood banked and return routes asked for in `ticks` (`camp_world`). With
/// `research_every`, the player's researched technologies change that often
/// (ticks), as an AI's do in a late game.
fn camp(distance: i32, watched: bool, ticks: u32, research_every: u32) -> (u32, u64) {
    let (mut w, _) = camp_world(distance, watched);
    let player = PlayerId(0);
    let before = w.gather_work().return_routes;
    for tick in 0..ticks {
        if research_every > 0 && tick % research_every == 0 {
            // Loom changes nothing a woodcutter's trip is timed with.
            // `complete_research` wakes the player's gatherers the same way.
            w.economy.players.get_mut(&player).unwrap().researched ^= crate::Tech::Loom.bit();
            w.wake_player_gatherers(player);
        }
        w.advance();
    }
    let wood = w.player_economy(player).unwrap().stockpile.wood;
    (wood, w.gather_work().return_routes - before)
}

#[test]
fn an_unwatched_camp_banks_the_watched_wood_within_fifteen_percent() {
    for distance in [4, 8, 16] {
        let (watched, _) = camp(distance, true, 6_000, 0);
        let (unwatched, _) = camp(distance, false, 6_000, 0);
        assert!(
            watched > 0,
            "{distance} tiles: the watched camp banked nothing"
        );
        let gap = (f64::from(unwatched) - f64::from(watched)) / f64::from(watched);
        assert!(
            gap.abs() <= 0.15,
            "{distance} tiles: unwatched {unwatched} against watched {watched} ({:+.1}%)",
            gap * 100.0
        );
    }
}

#[test]
fn an_unwatched_woodcutter_asks_for_no_return_route() {
    let (_, watched) = camp(8, true, 6_000, 0);
    let (_, unwatched) = camp(8, false, 6_000, 0);
    assert!(
        watched > 2 * VILLAGERS as u64,
        "watched return routes: {watched}"
    );
    assert_eq!(
        unwatched, 0,
        "return routes: unwatched {unwatched} against watched {watched}"
    );
}

/// A late game's AI finishes a technology every few seconds. A trip only
/// banks when it is due, so a technology that ended every trip begun before
/// it (B2a, #1382) left most trips unbanked: CI's late stage lost 57%.
#[test]
fn an_unwatched_camp_keeps_its_trips_while_the_player_researches() {
    let (watched, _) = camp(8, true, 6_000, 200);
    let (unwatched, _) = camp(8, false, 6_000, 200);
    let gap = (f64::from(unwatched) - f64::from(watched)) / f64::from(watched);
    assert!(
        gap.abs() <= 0.15,
        "unwatched {unwatched} against watched {watched} ({:+.1}%)",
        gap * 100.0
    );
}

#[test]
fn the_survey_receipt_counts_the_timber_actually_banked() {
    fn run(tag: bool) -> (u32, u64, u64) {
        let (mut w, workers) = camp_world(8, false);
        let timber = |w: &GameWorld| w.player_economy(PlayerId(0)).unwrap().stockpile.wood;
        let before = timber(&w);
        if tag {
            for id in workers {
                w.count_woodlot(id);
            }
        }
        assert_eq!(timber(&w), before);
        for _ in 0..1800 {
            w.advance();
            let gain = timber(&w) - before;
            if gain > 0 {
                return (
                    gain,
                    w.route_metrics.woodlot_paid,
                    w.route_metrics.woodlot_returns,
                );
            }
            assert_eq!(w.route_metrics.woodlot_paid, 0);
        }
        panic!("no delivery")
    }
    let (gain, paid, loads) = run(true);
    assert_eq!(paid, u64::from(gain));
    assert!(loads > 0);
    assert_eq!(run(false), (gain, 0, 0));
}

#[test]
fn unwatched_first_trip_finishes_the_carried_load_once() {
    let (mut w, ids) = camp_world(4, false);
    let id = ids[0];
    let tree =
        ResourceNode::starting(TileCoord::new(TOWN.x + 8, TOWN.y - 8), ResourceKind::Wood).unwrap();
    let initial = w.resource_remaining(tree.id).unwrap();
    let index = w.lookup[&id];
    w.units[index].state.carried = Some(crate::CarriedResource {
        kind: ResourceKind::Wood,
        amount: 9,
    });
    for (before, expected) in [(0, 1), (1, 11)] {
        for _ in 0..2_000 {
            let changes = w.advance();
            if w.resource_remaining(tree.id) != Some(initial - before) {
                if before == 0 {
                    assert!(changes.iter().any(|u| u.id == id && u.carried.is_none()));
                }
                break;
            }
        }
        assert_eq!(w.resource_remaining(tree.id), Some(initial - expected));
        assert_eq!(w.unit(id).unwrap().carried, None);
    }
}

#[test]
fn upgrading_a_partial_trip_preserves_its_walk() {
    fn first_delivery(upgrade_tick: u64) -> u64 {
        let (mut w, ids) = camp_world(16, false);
        let id = ids[0];
        let index = w.lookup[&id];
        w.units[index].state.carried = Some(crate::CarriedResource {
            kind: ResourceKind::Wood,
            amount: 9,
        });
        let player = PlayerId(0);
        for tick in 0..2_000 {
            if tick == upgrade_tick {
                let owner = w.economy.players.get_mut(&player).unwrap();
                owner.researched |= crate::Tech::DoubleBitAxe.bit();
                w.wake_player_gatherers(player);
            }
            w.advance();
            if w.unit(id).unwrap().carried.is_none() {
                return tick;
            }
        }
        panic!("no delivery");
    }
    // Both upgrades precede arrival. The same one wood and walk are due.
    assert_eq!(first_delivery(2), first_delivery(0));
}

#[test]
fn a_shortened_first_load_resumes_on_its_original_tick() {
    use crate::game_world::tests::snapshot_roundtrip::roundtrip;

    fn fresh() -> GameWorld {
        let mut world = wide_world();
        world.set_unwatched_trips(true);
        world.set_human_seats(&[PlayerId(1)]);
        look(&mut world, FAR);
        world
    }

    // An order saved before departure gets its first trip when reissued.
    let (orders, _) = camp_world(16, false);
    let (mut working, _) = roundtrip(&orders, fresh());
    working.advance();
    let before = working.snapshot([0; 32]).unwrap();
    let (id, due, short) = before
        .units
        .iter()
        .find_map(|record| {
            let (load, short) = record.gather.trip()?;
            (short > 0).then_some((record.unit.id, load.due, short))
        })
        .expect("at least one short first cart");
    assert!(due > working.tick.0);

    // Time has passed. Reissuing the same job from scratch would delay it.
    let (restored, report) = roundtrip(&working, fresh());
    assert_eq!(report.units_lost, 0);
    let after = restored.snapshot([0; 32]).unwrap();
    let record = after.units.iter().find(|r| r.unit.id == id).unwrap();
    let (trip, amount) = record.gather.trip().expect("a timed trip");
    assert_eq!((trip.due, amount), (due, short));
}

#[test]
fn training_at_the_dropoff_preserves_the_delivery_tick_and_amount() {
    fn delivery(train: bool) -> (u64, u16) {
        let (mut w, _) = camp_world(4, false);
        let player = PlayerId(0);
        let town = w
            .player_buildings_of(player, BuildingKind::TownCenter)
            .next()
            .unwrap()
            .id;
        // The camp starts with twenty workers and housing for five.
        // Leave a bed for the recruit in both versions of this world.
        for x in [120, 124, 128, 132] {
            w.insert_building(
                player,
                BuildingKind::House,
                aoe_core::TileRect::from_xywh(x, 120, 2, 2),
                true,
            )
            .unwrap();
        }
        if train {
            w.economy.players.get_mut(&player).unwrap().stockpile.food = 500;
            w.issue_train(player, town, UnitKind::Villager).unwrap();
        }
        w.advance();
        if train {
            assert!(w.building(town).unwrap().production_queue[0].progress_ticks > 0);
        }
        let saved = w.snapshot([0; 32]).unwrap();
        let (trip, _) = saved.units.iter().find_map(|r| r.gather.trip()).unwrap();
        assert_eq!(trip.dropoff, town);
        let node = trip.site.0;
        let before = w.resource_remaining(node).unwrap();
        for _ in 0..2_000 {
            w.advance();
            let taken = before - w.resource_remaining(node).unwrap();
            if taken > 0 {
                return (w.tick.0, taken);
            }
        }
        panic!("no delivery")
    }
    assert_eq!(delivery(false), delivery(true));
}

#[test]
fn watching_a_cutter_on_the_way_home_keeps_its_load_without_banking_it() {
    for (available, research) in [(10, false), (10, true), (3, false), (1, true)] {
        interrupt_return(available, research);
    }
}

fn interrupt_return(available: u16, research: bool) {
    let (mut w, ids) = camp_world(16, false);
    let id = ids[0];
    w.advance();
    let saved = w.snapshot([0; 32]).unwrap();
    let record = saved.units.iter().find(|r| r.unit.id == id).unwrap();
    let (trip, short) = record.gather.trip().unwrap();
    assert_eq!(short, 0);
    let tree = trip.site.0;
    let before = w.resource_remaining(tree).unwrap();
    while w.tick.0 + 2 < trip.due {
        w.advance();
    }
    assert_eq!(w.resource_remaining(tree), Some(before));
    let bank = |w: &GameWorld| w.player_economy(PlayerId(0)).unwrap().stockpile.wood;
    let stock = bank(&w);
    if research {
        let player = PlayerId(0);
        w.economy.players.get_mut(&player).unwrap().researched ^= crate::Tech::Loom.bit();
        w.wake_player_gatherers(player);
    }
    let at_wake = if available < 10 {
        let Terrain::Map { generator, overlay } = &mut w.terrain else {
            unreachable!()
        };
        overlay
            .deplete(generator, tree, before - available)
            .unwrap();
        available
    } else {
        before
    };
    look(&mut w, TOWN);
    w.advance();
    assert_eq!(w.unit(id).unwrap().carried.unwrap().amount, available);
    let task = w.economy.gatherers.get(&id).unwrap();
    let piece = u64::from(w.config.tick_hz) * 1_000_000;
    assert_eq!(task.credits_at(w.tick.0) / piece, u64::from(10 - available));
    assert_eq!(w.resource_remaining(tree), Some(at_wake - available));
    assert_eq!(bank(&w), stock);
    w.advance();
    assert_eq!(w.resource_remaining(tree), Some(at_wake - available));
}

#[test]
fn watching_a_cutter_before_arrival_takes_no_wood() {
    let (mut w, ids) = camp_world(16, false);
    w.advance();
    let id = ids[0];
    let saved = w.snapshot([0; 32]).unwrap();
    let record = saved.units.iter().find(|r| r.unit.id == id).unwrap();
    let tree = record.gather.trip().unwrap().0.site.0;
    let before = w.resource_remaining(tree);
    look(&mut w, TOWN);
    w.advance();
    assert!(w.unit(id).unwrap().carried.is_none());
    assert_eq!(w.resource_remaining(tree), before);
}
