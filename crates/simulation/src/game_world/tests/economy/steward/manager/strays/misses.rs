//! Why no town was found for a stray, and how often for the same one.
use super::*;

/// A wall from edge to edge: no villager west of it can walk to a town.
fn wall_off(w: &mut GameWorld) {
    for y in 0..w.config().height_tiles {
        w.insert_building(
            PlayerId(0),
            BuildingKind::StoneWall,
            TileRect::from_xywh(50, y, 1, 1),
            true,
        )
        .unwrap();
    }
}

/// Plays up to the first visit after the idle minute.
fn idle_a_minute(w: &mut GameWorld) {
    let ticks = 60 * w.config().tick_hz;
    advance(w, ticks);
}

fn visits(w: &mut GameWorld, count: u32) {
    for _ in 0..count {
        pass(w);
    }
}

#[test]
fn a_miss_when_every_town_is_full_is_counted_as_no_room() {
    let (mut w, _, steward) = active();
    set_cap(&mut w, steward, 0);
    villager_at(&mut w, 10, 10);
    idle_a_minute(&mut w);
    visits(&mut w, 4);
    let counts = w.counters();
    assert!(counts["stray_no_room"] > 1);
    assert_eq!(counts["stray_no_room"], counts["stray_misses"]);
    assert_eq!(counts["stray_repeats"], counts["stray_misses"] - 1);
    assert_eq!(counts["stray_tiles"], 0, "a full town is not walked to");
}

#[test]
fn a_miss_behind_a_wall_is_counted_as_no_way() {
    let (mut w, _, _) = active();
    wall_off(&mut w);
    villager_at(&mut w, 10, 10);
    idle_a_minute(&mut w);
    visits(&mut w, 6);
    let counts = w.counters();
    assert!(counts["stray_no_way"] > 1);
    assert_eq!(counts["stray_no_room"], 0);
    assert_eq!(
        counts["stray_no_way"] + counts["stray_unknown"],
        counts["stray_misses"]
    );
    assert_eq!(counts["stray_repeats"], counts["stray_no_way"] - 1);
}

#[test]
fn a_way_still_being_worked_out_is_counted_as_unknown() {
    let (mut w, _, _) = detour_world();
    let stray = villager_at(&mut w, 416, 512);
    idle_a_minute(&mut w);
    let mut looks = 0;
    while !w.economy.stewards.transfers.contains_key(&stray) {
        pass(&mut w);
        looks += 1;
        assert!(looks < 32, "the way is never found");
    }
    let counts = w.counters();
    assert!(counts["stray_unknown"] > 0, "the way took no working out");
    assert_eq!(counts["stray_unknown"], counts["stray_misses"]);
    assert_eq!(counts["stray_repeats"], 0);
}

#[test]
fn two_strays_missed_once_each_repeat_nothing() {
    let (mut w, _, steward) = active();
    set_cap(&mut w, steward, 0);
    villager_at(&mut w, 10, 10);
    villager_at(&mut w, 12, 10);
    idle_a_minute(&mut w);
    while w.counters()["stray_misses"] == 0 {
        w.advance();
    }
    let counts = w.counters();
    assert_eq!((counts["stray_misses"], counts["stray_repeats"]), (2, 0));
}
