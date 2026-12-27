//! Towns nobody watches that are still building (#2578).
use super::super::{farming::farmland, manager::active};
use super::*;

/// All the owner's buildings of a kind, and those still going up.
fn count(w: &GameWorld, kind: BuildingKind) -> (usize, usize) {
    let all = w.player_buildings_of(PlayerId(0), kind);
    all.fold((0, 0), |(all, rising), b| {
        (all + 1, rising + usize::from(!b.is_complete()))
    })
}

fn short(w: &GameWorld) -> u64 {
    w.config().ticks(crate::STEWARD_RULES.full_visit_ticks)
}

/// Such a town laid one house in half a minute, a watched one the next in three seconds.
#[test]
fn an_unseen_town_lays_the_next_house_as_soon_as_the_last_one_stands() {
    let (mut w, center, steward) = active();
    for index in 0..40 {
        let tile = TileCoord::new(120 + 2 * (index % 8), 120 + 2 * (index / 8));
        let at = WorldPosition::from_tile_center(tile).unwrap();
        w.spawn_villager(PlayerId(0), at).unwrap();
    }
    w.set_human_seats(&[PlayerId(1)]);
    w.set_steward_town_center(steward, None);
    w.set_steward_town_center(steward, Some(center));
    let (mut all, mut rising) = count(&w, BuildingKind::House);
    let (mut finished, mut waits, mut rests) = (None, Vec::new(), false);
    for _ in 0..200 * w.config().tick_hz {
        w.advance();
        let now = count(&w, BuildingKind::House);
        if now.0 - now.1 > all - rising {
            finished = Some(w.tick.0);
        }
        if now.0 > all {
            waits.extend(finished.take().map(|at| w.tick.0 - at));
        }
        (all, rising) = now;
        rests |= w.economy.steward_homes[&steward].council_at > w.tick.0 + 2 * short(&w);
    }
    assert!(!waits.is_empty(), "the town laid no second house");
    assert!(waits.iter().all(|&wait| wait <= short(&w)), "{waits:?}");
    assert!(rests, "no visits in between while nothing waits");
}

/// It used to come back three seconds after every foundation, though nothing had
/// changed: a finished field is no reason for the next one either.
#[test]
fn an_unseen_town_that_laid_its_fields_meets_again_at_its_turn() {
    let (mut w, steward, _) = farmland(8);
    w.set_human_seats(&[PlayerId(1)]);
    // An empty store puts food first.
    let owner = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    owner.stockpile.food = 0;
    let (mut fields, mut waits) = (0, Vec::new());
    for _ in 0..30 * w.config().tick_hz {
        w.advance();
        let laid = count(&w, BuildingKind::Farm).0;
        if laid > fields {
            fields = laid;
            let next = w.economy.steward_homes[&steward].council_at;
            assert!(next > 0, "the meeting ended without a date");
            waits.push(next.saturating_sub(w.tick.0));
        }
    }
    assert_eq!(fields, 8, "a villager waits for a field: {waits:?}");
    let last = waits.last().unwrap();
    assert!(*last > 2 * short(&w), "{waits:?}");
}

/// A town short of wood looked again only at its next turn, half a minute later.
#[test]
fn wood_for_the_house_brings_the_next_meeting() {
    let (mut w, steward, workers) = farmland(12);
    w.set_human_seats(&[PlayerId(1)]);
    let home = w.economy.steward_homes.get_mut(&steward).unwrap();
    for &id in &workers {
        home.workers.insert(id);
        let job = (steward, ResourceKind::Wood);
        w.economy.stewards.controlled.insert(id, job);
    }
    let houses: Vec<_> = w
        .player_buildings_of(PlayerId(0), BuildingKind::House)
        .map(|b| b.id)
        .collect();
    for id in houses {
        w.remove_building(id);
    }
    let cost = w.building_cost(PlayerId(0), BuildingKind::House).wood;
    let store = |w: &mut GameWorld, wood| {
        let owner = w.economy.players.get_mut(&PlayerId(0)).unwrap();
        owner.stockpile.wood = wood;
    };
    for _ in 0..40 * w.config().tick_hz {
        store(&mut w, cost - 1);
        w.advance();
    }
    assert_eq!(count(&w, BuildingKind::House).0, 0);
    let next = w.economy.steward_homes[&steward].council_at;
    assert!(next > w.tick.0 + short(&w), "{next}, now {}", w.tick.0);
    let recalls = w.route_metrics.town_recalls;
    store(&mut w, cost);
    let ticks = w.config().ticks(crate::STEWARD_RULES.period_ticks);
    advance(&mut w, ticks as u32);
    assert_eq!(count(&w, BuildingKind::House).0, 1, "no house for the wood");
    assert!(w.route_metrics.town_recalls > recalls);
}

/// Walls on every side of a villager.
pub(super) fn shut_in(w: &mut GameWorld, id: EntityId) {
    let at = w.unit(id).unwrap().position.tile_floor();
    for (dx, dy) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
        let tile = TileCoord::new(at.x + dx, at.y + dy);
        if tile != at && w.building_at(tile).is_none() {
            let rect = aoe_core::TileRect::from_xywh(tile.x, tile.y, 1, 1);
            w.insert_building(PlayerId(0), BuildingKind::StoneWall, rect, true)
                .unwrap();
        }
    }
}

/// Orders for buildings and fields that the game refused for want of a way.
fn no_way(w: &GameWorld) -> u64 {
    let counters = w.counters();
    counters["steward_build_no_way"] + counters["steward_farm_no_way"]
}

/// The house was always ordered from the first villager without a load.
#[test]
fn a_full_unseen_town_builds_its_house_though_its_first_villager_is_shut_in() {
    let (mut w, steward, workers) = farmland(12);
    w.set_human_seats(&[PlayerId(1)]);
    // They work for the town, and the one shut in comes first.
    let home = w.economy.steward_homes.get_mut(&steward).unwrap();
    for &id in &workers {
        home.workers.insert(id);
        let job = (steward, ResourceKind::Wood);
        w.economy.stewards.controlled.insert(id, job);
    }
    shut_in(&mut w, workers[0]);
    let houses: Vec<_> = w
        .player_buildings_of(PlayerId(0), BuildingKind::House)
        .map(|b| b.id)
        .collect();
    for id in houses {
        w.remove_building(id);
    }
    let ticks = 60 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert!(count(&w, BuildingKind::House).0 > 0, "no house was laid");
    assert_eq!(no_way(&w), 0, "orders to places nobody can walk to");
}

/// It gave the same refused orders at every meeting, three seconds apart.
#[test]
fn an_unseen_town_whose_villagers_are_all_shut_in_waits_for_its_turn() {
    let (mut w, steward, workers) = farmland(4);
    w.set_human_seats(&[PlayerId(1)]);
    let owner = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    owner.stockpile.food = 0;
    for &id in &workers {
        shut_in(&mut w, id);
    }
    let mut rests = 0;
    for _ in 0..90 * w.config().tick_hz {
        let before = w.economy.steward_homes[&steward].council_at;
        w.advance();
        let next = w.economy.steward_homes[&steward].council_at;
        if next != before && next > w.tick.0 {
            assert!(next > w.tick.0 + 2 * short(&w), "{next}, now {}", w.tick.0);
            rests += 1;
        }
    }
    assert!(rests > 0, "the town never met");
    assert_eq!(no_way(&w), 0, "orders to places nobody can walk to");
}

/// Gold is first but there is no mine. A former house builder can sow a
/// field even when the first worker in the same neighbourhood cannot.
#[test]
fn the_next_builder_gets_a_field_when_gold_is_unavailable() {
    fn wait_for_work(block_first: bool) -> u64 {
        let (mut w, steward, workers) = farmland(2);
        let seat = PlayerId(0);
        let center = w.steward_town_center(steward).unwrap();
        w.set_steward_town_center(steward, None);
        w.set_human_seats(&[PlayerId(1)]);
        w.set_diplomacy_ai_seats(&[seat]);
        let builder = workers[1];
        let house = w
            .issue_build(
                seat,
                &[builder],
                BuildingKind::House,
                TileCoord::new(118, 115),
                false,
            )
            .unwrap();
        let hz = u64::from(w.config().tick_hz);
        for _ in 0..90 * hz {
            w.advance();
            if w.building(house).unwrap().is_complete() {
                break;
            }
        }
        assert!(w.building(house).unwrap().is_complete());
        assert!(w.is_stray_idle(&w.unit(builder).unwrap()));
        let idle = w.tick.0;
        if block_first {
            shut_in(&mut w, workers[0]);
        }
        let stock = &mut w.economy.players.get_mut(&seat).unwrap().stockpile;
        stock.gold = 0;
        stock.food = 100;
        w.set_steward_town_center(steward, Some(center));
        for _ in 0..60 * hz {
            w.advance();
            if w.steward_controller(builder) == Some(steward) {
                assert!(count(&w, BuildingKind::Farm).0 > 0);
                break;
            }
        }
        assert_eq!(no_way(&w), 0);
        w.tick.0 - idle
    }
    let open = wait_for_work(false);
    assert!(open < 200, "open town waited {open} ticks");
    let blocked = wait_for_work(true);
    assert_eq!(blocked, open, "ticks from finishing the House to farming");
}
