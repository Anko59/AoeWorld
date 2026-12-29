//! Towns nobody watches that are still building (#2578).
use super::super::farming::farmland;
use super::*;

/// All the owner's buildings of a kind, and those still going up.
fn count(w: &GameWorld, kind: BuildingKind) -> (usize, usize) {
    let all = w.player_buildings_of(PlayerId(0), kind);
    all.fold((0, 0), |(all, rising), b| {
        (all + 1, rising + usize::from(!b.is_complete()))
    })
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
