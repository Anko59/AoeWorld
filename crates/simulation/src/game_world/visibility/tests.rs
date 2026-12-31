use super::PlayerVision;
use crate::{GameBuilding, GameWorld};
use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig};

mod fog_cycle;

#[test]
fn moving_sight_visits_only_the_disc_difference_in_gain_then_loss_order() {
    use super::Observer;
    use super::change::{Change, Scratch};

    let size = (41, 36);
    for los in [0, 5, 8, 255] {
        let mut vision = PlayerVision::default();
        let mut scratch = Scratch::default();
        let mut old = Observer {
            player: PlayerId(1),
            center: TileCoord::new(0, 0),
            los,
        };
        let fixed = Observer {
            center: TileCoord::new(33, 30),
            ..old
        };
        for observer in [old, fixed] {
            vision.apply_change(
                Change::Disc {
                    observer,
                    add: true,
                },
                size,
                &mut scratch,
            );
        }
        for (x, y) in [
            (1, 0),
            (3, 4),
            (30, 31),
            (32, 32),
            (40, 35),
            (40, 0),
            (0, 0),
        ] {
            let new = Observer {
                center: TileCoord::new(x, y),
                ..old
            };
            let before = vision.tile_work;
            vision.apply_change(Change::Edge { old, new }, size, &mut scratch);
            let mut work = 0;
            let mut gains = Vec::new();
            let mut losses = Vec::new();
            for y in 0..size.1 {
                for x in 0..size.0 {
                    let sees = |o: Observer| {
                        (x - o.center.x).pow(2) + (y - o.center.y).pow(2) <= i32::from(los).pow(2)
                    };
                    let tile = TileCoord::new(x, y);
                    assert_eq!(
                        vision.state(tile) == super::TileVisibility::Visible,
                        sees(new) || sees(fixed),
                    );
                    if sees(old) == sees(new) {
                        continue;
                    }
                    work += 1;
                    if sees(fixed) {
                        continue;
                    }
                    if sees(new) {
                        gains.push(tile);
                    } else {
                        losses.push((tile, false));
                    }
                }
            }
            assert_eq!(vision.tile_work - before, work);
            assert_eq!(scratch.entered, gains);
            let flips = gains.into_iter().map(|t| (t, true)).chain(losses);
            assert!(scratch.flips.iter().copied().eq(flips));
            old = new;
        }
    }
}

#[test]
fn a_fogged_subscription_cannot_mask_another_view_or_a_fog_toggle() {
    let config = WorldConfig::new(256, 256, Seed(7)).expect("map");
    let mut world = GameWorld::new(config).expect("world");
    let at = |tile| aoe_core::WorldPosition::from_tile_center(tile).expect("position");
    let tile = TileCoord::new(200, 200);
    world
        .spawn_militia(PlayerId(0), at(TileCoord::new(8, 8)))
        .expect("far scout");
    world.spawn_militia(PlayerId(1), at(tile)).expect("owner");
    let view = crate::HumanView {
        player: PlayerId(0),
        region: TileRect::from_xywh(192, 192, 16, 16),
        unit_zoom: true,
    };
    let owner = crate::HumanView {
        player: PlayerId(1),
        ..view
    };
    world.set_human_views(&[view, owner]);
    assert_eq!(world.human_views(), &[view, owner]);
    assert_eq!(world.vision.watched_views, [owner]);
    assert!(world.watched_tile(tile));
    world.set_human_views(&[view]);
    world.tick.0 += world.config.ticks(40);
    assert!(!world.watched_tile(tile));
    world.set_fog_disabled(true);
    world.set_human_views(&[view]);
    assert!(world.watched_tile(tile));
    world.set_human_views(&[]);
    assert!(world.human_views().is_empty());
}

/// A panning client leaves one grace region behind, not one per subscription.
#[test]
fn a_panning_view_keeps_one_grace_region_and_it_expires() {
    let mut world = GameWorld::new(WorldConfig::new(512, 512, Seed(1)).unwrap()).unwrap();
    let view = |x| crate::HumanView {
        player: PlayerId(0),
        region: TileRect::from_xywh(x, 100, 40, 40),
        unit_zoom: true,
    };
    for x in (0..400).step_by(20) {
        world.set_human_views(&[view(x)]);
        world.advance();
    }
    assert_eq!(world.vision.recent_views.len(), 1);
    // The region left last is still watched; one left long ago is not.
    assert!(world.watched_tile(TileCoord::new(370, 120)));
    assert!(!world.watched_tile(TileCoord::new(100, 120)));
    for _ in 0..world.config.ticks(40) {
        world.set_human_views(&[view(380)]);
        world.advance();
    }
    assert!(world.vision.recent_views.is_empty());
    assert!(!world.watched_tile(TileCoord::new(340, 120)));
}

#[test]
fn crowded_sight_keeps_exact_counts_across_the_byte_boundary() {
    let mut vision = PlayerVision::default();
    let a = TileCoord::new(31, 31);
    let b = TileCoord::new(0, 0);
    for n in 0..70_000 {
        assert_eq!(vision.raise_visible(a), n == 0);
        if n < 256 {
            assert_eq!(vision.raise_visible(b), n == 0);
        }
    }
    assert_eq!(vision.visible_tiles, 2);
    for n in 1..=256 {
        assert_eq!(vision.lower_visible(b), n == 256);
    }
    assert!(!vision.lower_visible(b));
    assert_eq!(vision.visible_tiles, 1);
    for n in 1..=70_000 {
        assert_eq!(vision.state(a), super::TileVisibility::Visible);
        assert_eq!(vision.lower_visible(a), n == 70_000);
    }
    assert_eq!(vision.visible_tiles, 0);
    assert!(vision.visible.is_empty());
}

#[test]
fn shared_buildings_detach_before_a_write_and_republish_only_to_watchers() {
    let owner = PlayerId(1);
    let absent = PlayerId(2);
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let id = world
        .place_town_center(owner, TileCoord::new(64, 64))
        .unwrap();
    let shared = |w: &GameWorld, p| {
        std::ptr::eq(
            w.economy.buildings.get(&id).unwrap(),
            w.remembered_building(p, id).unwrap(),
        )
    };
    let snapshot = world.vision.players[&owner].remembered[&id].clone();
    let hp = snapshot.hp;
    world
        .vision
        .players
        .entry(absent)
        .or_default()
        .remembered
        .insert(id, snapshot);
    assert!(shared(&world, owner) && shared(&world, absent));
    let before = world.retained_memory_bytes()["remembered_buildings"];

    world.building_mut(id).unwrap().hp -= 1;
    assert!(!shared(&world, owner));
    assert_eq!(world.remembered_building(owner, id).unwrap().hp, hp);
    let after = world.retained_memory_bytes()["remembered_buildings"];
    assert_eq!(
        after - before,
        size_of::<GameBuilding>() + 2 * size_of::<usize>()
    );

    world.remember_changed_buildings();
    assert!(shared(&world, owner));
    assert_eq!(world.remembered_building(owner, id).unwrap().hp, hp - 1);
    assert!(!shared(&world, absent));
    assert_eq!(world.remembered_building(absent, id).unwrap().hp, hp);
}

#[test]
fn sight_on_a_footprint_stops_at_its_edges_across_counter_chunks() {
    let mut vision = PlayerVision::default();
    for (x, y) in [(-1, 0), (0, 0), (31, 32), (32, 31), (65, 64)] {
        vision.raise_visible(TileCoord::new(x, y));
    }
    let lost = TileCoord::new(32, 32);
    vision.raise_visible(lost);
    vision.lower_visible(lost);
    for x in [-2, 0, 1, 30, 31, 32, 33] {
        for y in [-1, 0, 2, 30, 31, 32, 33] {
            for (width, height) in [(0, 1), (1, 1), (3, 5), (32, 32), (70, 65)] {
                let rect = TileRect::from_xywh(x, y, width, height);
                let any = (y..rect.max.y).any(|j| {
                    (x..rect.max.x).any(|i| {
                        vision.state(TileCoord::new(i, j)) == super::TileVisibility::Visible
                    })
                });
                assert_eq!(vision.any_visible(rect), any, "{rect:?}");
            }
        }
    }
}
