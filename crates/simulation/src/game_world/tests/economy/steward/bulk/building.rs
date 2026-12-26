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

/// Every foundation counts, not only houses and camps.
#[test]
fn a_visit_that_lays_a_field_is_followed_by_the_next_within_seconds() {
    let (mut w, steward, _) = farmland(8);
    w.set_human_seats(&[PlayerId(1)]);
    // An empty store puts food first.
    let owner = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    owner.stockpile.food = 0;
    let mut fields = 0;
    for _ in 0..30 * w.config().tick_hz {
        w.advance();
        let laid = count(&w, BuildingKind::Farm).0;
        if laid > fields {
            fields = laid;
            let next = w.economy.steward_homes[&steward].council_at;
            assert!(next > 0, "the meeting ended without a date");
            assert!(next <= w.tick.0 + short(&w), "{next}, now {}", w.tick.0);
        }
    }
    assert!(fields > 0, "no field was laid");
}
