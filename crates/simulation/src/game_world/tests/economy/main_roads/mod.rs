//! Main roads between the towns of one player.
use super::bridges::river_fixture::river_width;
use super::*;
use crate::{Age, Stockpile, VassalSettings};
use aoe_core::TileRect;
use std::collections::BTreeSet;

mod unseen;

const P: PlayerId = PlayerId(0);
const FIRST: TileRect = TileRect::from_xywh(40, 60, 4, 4);

fn center(tile: TileCoord) -> WorldPosition {
    WorldPosition::from_tile_center(tile).unwrap()
}

fn town(w: &mut GameWorld, rect: TileRect) -> EntityId {
    w.insert_building(P, BuildingKind::TownCenter, rect, true)
        .unwrap()
}

/// A rich player without fog, his first town on `rect` and forty villagers
/// below it.
fn realm_in(mut w: GameWorld, rect: TileRect) -> (GameWorld, EntityId) {
    w.set_fog_disabled(true);
    let first = town(&mut w, rect);
    let p = w.economy.players.get_mut(&P).unwrap();
    p.age = Age::Castle;
    p.stockpile = Stockpile {
        food: 10_000,
        wood: 10_000,
        gold: 10_000,
        stone: 10_000,
    };
    for n in 0..40 {
        let tile = TileCoord::new(rect.min.x + n % 10, rect.max.y + 6 + n / 10);
        // A tree may stand there on a map with resources.
        let _ = w.spawn_villager(P, center(tile));
    }
    w.remove_animals(crate::AnimalKind::Wolf);
    (w, first)
}

fn realm() -> (GameWorld, EntityId) {
    realm_in(world(), FIRST)
}

fn seat(w: &mut GameWorld, kind: UnitKind, building: EntityId) -> EntityId {
    let rect = w.building(building).unwrap().footprint;
    let beside = TileCoord::new(rect.min.x - 1, rect.min.y + 1);
    let id = w.spawn_kind(P, kind, center(beside)).unwrap();
    w.issue_garrison(P, id, building).unwrap();
    advance(w, 2);
    id
}

fn roads(w: &GameWorld) -> BTreeSet<TileCoord> {
    w.buildings()
        .filter(|b| b.kind == BuildingKind::Road && b.is_complete())
        .map(|b| b.footprint.min)
        .collect()
}

fn beside(rect: TileRect, tile: TileCoord) -> bool {
    (rect.min.x - 1..=rect.max.x).contains(&tile.x)
        && (rect.min.y - 1..=rect.max.y).contains(&tile.y)
}

/// Whether finished road, or a field on the way, leads from beside `a` to
/// beside `b`.
fn joined(w: &GameWorld, a: TileRect, b: TileRect) -> bool {
    let mut left = roads(w);
    for field in w.buildings().filter(|b| b.kind == BuildingKind::Farm) {
        let rect = field.footprint;
        for y in rect.min.y..rect.max.y {
            left.extend((rect.min.x..rect.max.x).map(|x| TileCoord::new(x, y)));
        }
    }
    let mut open: Vec<TileCoord> = left.iter().copied().filter(|&t| beside(a, t)).collect();
    while let Some(tile) = open.pop() {
        if beside(b, tile) {
            return true;
        }
        for y in -1..=1 {
            for x in -1..=1 {
                let next = TileCoord::new(tile.x + x, tile.y + y);
                if left.remove(&next) {
                    open.push(next);
                }
            }
        }
    }
    false
}

fn play_until(w: &mut GameWorld, done: impl Fn(&GameWorld) -> bool) {
    for _ in 0..400 {
        if done(w) {
            return;
        }
        advance(w, 50);
    }
    panic!("not reached; {} tiles of road stand", roads(w).len());
}

fn laid(w: &GameWorld) -> u64 {
    w.counters()["main_road_tiles"]
}

#[test]
fn a_steward_joins_two_towns_once_and_heals_the_road() {
    let (mut w, first) = realm();
    let second = TileRect::from_xywh(80, 70, 4, 4);
    town(&mut w, second);
    seat(&mut w, UnitKind::Steward, first);
    play_until(&mut w, |w| joined(w, FIRST, second));
    // Thirty-six columns lie between the two towns.
    let tiles = laid(&w);
    assert!((36..=40).contains(&tiles), "{tiles} tiles laid");
    advance(&mut w, 1_000);
    assert_eq!(laid(&w), tiles, "joined towns need no more road");

    let gap = w
        .buildings()
        .find(|b| b.kind == BuildingKind::Road && b.footprint.min.x == 60)
        .unwrap()
        .id;
    w.remove_building(gap);
    assert!(!joined(&w, FIRST, second));
    play_until(&mut w, |w| joined(w, FIRST, second));
    assert_eq!(laid(&w), tiles + 1, "only the gap is laid again");
}

#[test]
fn three_towns_get_a_tree_and_not_a_triangle() {
    let (mut w, first) = realm();
    let second = TileRect::from_xywh(70, 60, 4, 4);
    let third = TileRect::from_xywh(56, 84, 4, 4);
    town(&mut w, second);
    town(&mut w, third);
    seat(&mut w, UnitKind::Steward, first);
    // The way to one of them may lead through the other.
    let all = |w: &GameWorld| {
        let sides = [(FIRST, second), (FIRST, third), (second, third)];
        sides.into_iter().filter(|&(a, b)| joined(w, a, b)).count() >= 2
    };
    play_until(&mut w, all);
    advance(&mut w, 2_000);
    // Two sides take about 26 and 20 tiles, a third one 20 more.
    let tiles = laid(&w);
    assert!(tiles <= 50, "{tiles} tiles laid");
}

#[test]
fn a_road_that_stands_is_used() {
    let (mut w, first) = realm();
    let second = TileRect::from_xywh(80, 60, 4, 4);
    town(&mut w, second);
    // Off the straight way, and still the cheaper one.
    for x in 48..76 {
        w.insert_building(
            P,
            BuildingKind::Road,
            TileRect::from_xywh(x, 67, 1, 1),
            true,
        )
        .unwrap();
    }
    seat(&mut w, UnitKind::Steward, first);
    play_until(&mut w, |w| joined(w, FIRST, second));
    let tiles = laid(&w);
    assert!(tiles <= 10, "{tiles} tiles laid beside a standing road");
}

#[test]
fn a_road_ends_at_a_field_that_is_still_being_laid() {
    let (mut w, first) = realm();
    let second = TileRect::from_xywh(80, 60, 4, 4);
    town(&mut w, second);
    // Fields close off the side of the town the road comes from.
    for y in [52, 56, 60, 64, 68] {
        let field = TileRect::from_xywh(76, y, 4, 4);
        w.insert_building(P, BuildingKind::Farm, field, false)
            .unwrap();
    }
    seat(&mut w, UnitKind::Steward, first);
    play_until(&mut w, |w| joined(w, FIRST, second));
    advance(&mut w, 1_000);
    // Thirty-two columns lie between the first town and the fields.
    let tiles = laid(&w);
    assert!(tiles <= 34, "{tiles} tiles laid");
}

#[test]
fn the_road_goes_around_a_wall() {
    let (mut w, first) = realm();
    let second = TileRect::from_xywh(80, 60, 4, 4);
    town(&mut w, second);
    for y in 50..80 {
        w.insert_building(
            P,
            BuildingKind::StoneWall,
            TileRect::from_xywh(62, y, 1, 1),
            true,
        )
        .unwrap();
    }
    seat(&mut w, UnitKind::Steward, first);
    play_until(&mut w, |w| joined(w, FIRST, second));
    let crossing: Vec<_> = roads(&w).into_iter().filter(|t| t.x == 62).collect();
    assert!(!crossing.is_empty());
    assert!(
        crossing.iter().all(|t| t.y < 50 || t.y >= 80),
        "{crossing:?}"
    );
}

#[test]
fn towns_on_two_shores_get_no_road() {
    let near = TileRect::from_xywh(10, 14, 4, 4);
    let (mut w, first) = realm_in(river_width(true, 30..34), near);
    town(&mut w, TileRect::from_xywh(40, 14, 4, 4));
    w.prepare_navigation(&|| false).unwrap();
    let villagers = w.units().filter(|u| u.kind == UnitKind::Villager);
    assert!(villagers.count() >= 20, "too few for a road crew");
    seat(&mut w, UnitKind::Steward, first);
    advance(&mut w, 2_000);
    assert_eq!(laid(&w), 0);
}

#[test]
fn nobody_seated_lays_no_road() {
    let (mut w, _) = realm();
    town(&mut w, TileRect::from_xywh(80, 60, 4, 4));
    advance(&mut w, 2_000);
    assert_eq!(laid(&w), 0);
}

#[test]
fn a_vassal_joins_far_towns_unless_his_road_setting_is_zero() {
    for density in [0, 50] {
        let (mut w, _) = realm();
        // Far outside the Vassal's own land.
        let second = TileRect::from_xywh(180, 60, 4, 4);
        town(&mut w, second);
        let castle = w
            .insert_building(
                P,
                BuildingKind::Castle,
                TileRect::from_xywh(40, 40, 4, 4),
                true,
            )
            .unwrap();
        let vassal = seat(&mut w, UnitKind::Vassal, castle);
        w.issue_vassal_settings(P, vassal, VassalSettings::new(0, density, 50))
            .unwrap();
        // A road begun in the two ticks before the order does not count.
        let before = laid(&w);
        advance(&mut w, 3_000);
        assert_eq!(laid(&w) > before, density > 0, "density {density}");
    }
}

#[test]
fn a_loaded_game_lays_the_same_road_to_its_end() {
    let (mut w, first) = realm();
    let second = TileRect::from_xywh(110, 85, 4, 4);
    town(&mut w, second);
    seat(&mut w, UnitKind::Steward, first);
    play_until(&mut w, |w| roads(w).len() >= 10);
    assert!(!joined(&w, FIRST, second));

    let saved = w.snapshot([0; 32]).unwrap();
    let mut loaded = world();
    loaded.restore_snapshot(&saved, [0; 32], &|| false).unwrap();
    loaded.set_fog_disabled(true);
    play_until(&mut w, |w| joined(w, FIRST, second));
    play_until(&mut loaded, |w| joined(w, FIRST, second));
    // The Stewards of the two games build at other places, and a house beside
    // a diagonal step costs one of the roads a tile more to go round it.
    let (one, other) = (roads(&w), roads(&loaded));
    assert!(other.is_superset(&one), "{one:?} and {other:?}");
    assert!(other.len() <= one.len() + 2);
}

#[test]
fn road_surveys_read_the_same_steps_before_and_after_a_bridge_and_a_house() {
    fn check(w: &GameWorld) {
        for y in 18..=22 {
            for x in 24..=37 {
                let t = TileCoord::new(x, y);
                assert_eq!(w.cached_tile_passable(t), w.tile_passable(t), "{t:?}");
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if (dx, dy) == (0, 0) {
                            continue;
                        }
                        let next = TileCoord::new(x + dx, y + dy);
                        assert_eq!(
                            w.road_ground_step(t, next),
                            w.terrain.crossable(t, next, w.config),
                            "{t:?} to {next:?}"
                        );
                    }
                }
            }
        }
    }

    let mut w = river_width(true, 30..34);
    check(&w);
    w.insert_building(
        P,
        BuildingKind::Bridge,
        TileRect::from_xywh(29, 20, 6, 1),
        true,
    )
    .unwrap();
    check(&w);
    w.insert_building(
        P,
        BuildingKind::House,
        TileRect::from_xywh(25, 19, 2, 2),
        true,
    )
    .unwrap();
    check(&w);
}
