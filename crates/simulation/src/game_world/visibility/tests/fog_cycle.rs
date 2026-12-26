//! Turning fog on (a fog cycle, every restore) asks no player that sees
//! nothing about a building, and applies the observers' discs through the
//! vision batch in slices. Both leave exactly what asking everyone and
//! applying every disc alone left.
mod scene;
use crate::{GameWorld, TileVisibility};
use aoe_core::{EntityId, PlayerId, TileCoord};
use scene::{at, house, observers, sheep, watchers, world};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn overview_lists_only_touched_pixels_in_order_even_after_a_reset() {
    let mut view = super::super::state::Overview::default();
    let pixels = [0, 63, 64, 128, 191, 255, 256, 511, 4096, u16::MAX];
    for &pixel in pixels.iter().rev() {
        assert!(view.touch(pixel, true));
    }
    assert!(!view.touch(64, true));
    assert!(!view.touch(64, false));
    assert!(view.touch(128, false));
    let reported = view.states();
    assert_eq!(reported, pixels.map(|p| (p, if p == 128 { 1 } else { 2 })));
    assert_eq!(reported.capacity(), pixels.len());
    view.clear_counts();
    assert_eq!(view.states(), pixels.map(|p| (p, 1)));
}

/// Times `step` asked one player whether it sees one building.
fn questions(w: &mut GameWorld, step: impl FnOnce(&mut GameWorld)) -> u64 {
    let before = w.vision.asked;
    step(w);
    w.vision.asked - before
}

/// A rebuild with live sight, or the one of a whole fog cycle.
fn rebuild(w: &mut GameWorld, cycle: bool) {
    if cycle {
        w.set_fog_disabled(true);
        w.set_fog_disabled(false);
    } else {
        w.rebuild_building_sight_index();
    }
}

/// Twenty houses of five players, each seen by its owner alone.
fn twenty_houses() -> GameWorld {
    let mut w = world();
    for n in 0..20_u16 {
        house(&mut w, n % 5, 40 + 10 * i32::from(n), 40, true);
    }
    w
}

/// Twenty scouts, eight houses and two owned sheep.
fn thirty_observers() -> GameWorld {
    let mut w = world();
    for n in 0..20_u16 {
        let x = 40 + 4 * i32::from(n);
        w.spawn_unit(PlayerId(n % 5), at(x, 40)).unwrap();
    }
    for n in 0..8_u16 {
        house(&mut w, n % 5, 40 + 4 * i32::from(n), 60, true);
    }
    sheep(&mut w, 60, 80, Some(0));
    sheep(&mut w, 64, 80, Some(3));
    w
}

/// Who sees each building, from the fog tiles alone.
fn seers(w: &GameWorld) -> BTreeMap<EntityId, BTreeSet<PlayerId>> {
    w.buildings()
        .map(|b| {
            let mut seers = BTreeSet::from([b.player]);
            if !b.is_unstarted() {
                for &player in w.vision.players.keys() {
                    if w.visibility_tiles(player, b.footprint).contains(&2) {
                        seers.insert(player);
                    }
                }
            }
            (b.id, seers)
        })
        .collect()
}

#[test]
fn a_rebuild_with_live_sight_asks_only_the_players_who_see() {
    let mut w = twenty_houses();
    for player in [5, 6] {
        let scout = w.spawn_unit(PlayerId(player), at(43, 42)).unwrap();
        w.remove_unit(scout);
        assert_eq!(w.vision_storage(PlayerId(player)).1, 0);
    }
    assert_eq!(w.vision.players.len(), 7);
    let live = questions(&mut w, |w| w.rebuild_building_sight_index());
    assert!((80..=100).contains(&live), "{live} questions with sight");
    assert_eq!(watchers(&w), seers(&w));
}

#[test]
fn private_foundations_stay_private_through_a_rebuild_and_a_fog_cycle() {
    let (owner, enemy) = (PlayerId(0), PlayerId(1));
    let mut w = world();
    w.spawn_unit(enemy, at(60, 64)).unwrap();
    let site = house(&mut w, 0, 62, 64, false);
    let tile = TileCoord::new(62, 64);
    for cycle in [false, true] {
        rebuild(&mut w, cycle);
        assert_eq!(w.visibility(enemy, tile), TileVisibility::Visible);
        assert_eq!(watchers(&w)[&site], BTreeSet::from([owner]));
        assert_eq!(w.building_at(tile), None);
        assert_eq!(w.building_at_for(enemy, tile), None);
        assert_eq!(w.building_at_for(owner, tile), Some(site));
        assert_eq!(w.vision.private_foundations.len(), 4);
        assert!(w.known_buildings(enemy).is_empty());
    }
    // Work makes it public: the enemy who sees the site watches at once.
    w.start_foundation(site).unwrap();
    assert_eq!(watchers(&w)[&site], BTreeSet::from([owner, enemy]));
    assert_eq!(w.building_at(tile), Some(site));
}

#[test]
fn a_fog_cycle_applies_its_thirty_observers_in_one_batch() {
    let mut w = thirty_observers();
    w.set_fog_disabled(true);
    let before = w.vision_batch_applications();
    w.set_fog_disabled(false);
    assert_eq!(observers(&w), 30);
    assert_eq!(w.vision_batch_applications() - before, 1);
}

#[test]
fn restoring_a_save_applies_its_sight_in_one_batch() {
    let saved = thirty_observers().snapshot([0; 32]).unwrap();
    let mut w = world();
    w.restore_snapshot(&saved, [0; 32], &|| false).unwrap();
    assert_eq!(observers(&w), 30);
    assert_eq!(w.vision_batch_applications(), 1);
}

#[test]
fn sight_after_a_fog_cycle_applies_at_once() {
    let mut w = twenty_houses();
    rebuild(&mut w, true);
    assert!(w.vision.batch.is_none());
    w.spawn_unit(PlayerId(0), at(80, 80)).unwrap();
    let tile = TileCoord::new(84, 80);
    assert_eq!(w.visibility(PlayerId(0), tile), TileVisibility::Visible);
}
