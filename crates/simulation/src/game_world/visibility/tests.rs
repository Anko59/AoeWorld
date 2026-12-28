use super::PlayerVision;
use crate::{GameBuilding, GameWorld};
use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig};

mod everything;
mod fog_cycle;

#[test]
fn viewer_batches_follow_the_volume_of_changes() {
    use super::batch::viewer_grain;
    assert_eq!(viewer_grain(0, 0), 1);
    assert_eq!(viewer_grain(18, 180), 18);
    assert_eq!(viewer_grain(17, 384), 6);
    assert_eq!(viewer_grain(2, 1024), 1);
}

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

fn remembered_building() -> GameBuilding {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let id = world
        .place_town_center(PlayerId(1), TileCoord::new(64, 64))
        .unwrap();
    world
        .buildings()
        .find(|building| building.id == id)
        .unwrap()
        .into_owned()
}

#[test]
fn repeated_haunt_replaces_its_footprint_without_duplicate_or_stale_tile_entries() {
    let building = remembered_building();
    let id = building.id;
    let old = building.footprint;
    let mut vision = PlayerVision::default();
    vision.remembered.insert(id, std::sync::Arc::new(building));
    for _ in 0..3 {
        vision.haunt(id, old);
    }
    assert_eq!(vision.ghost_sites.len(), 1);
    assert!(vision.ghost_tiles.values().all(|ids| ids == &[id]));

    let new = TileRect::from_xywh(100, 100, 4, 4);
    let seen = vision.remembered.get_mut(&id).unwrap();
    std::sync::Arc::make_mut(seen).footprint = new;
    vision.haunt(id, new);
    assert_eq!(vision.ghost_sites[&id], new);
    assert!(vision.remembered.contains_key(&id));
    assert_eq!(vision.ghost_tiles.len(), 16);
    assert!(vision.ghost_tiles.keys().all(|tile| new.contains(*tile)));
    assert!(vision.ghost_tiles.values().all(|ids| ids == &[id]));
    vision.exorcise(id);
    assert!(vision.remembered.is_empty());
    assert!(vision.changed.contains(&id));
    assert!(vision.ghost_sites.is_empty());
    assert!(vision.ghost_tiles.is_empty());
}

/// A fog view reported unchanged since a revision is the view held then:
/// the fan-out skips rebuilding only views that would be equal.
#[test]
fn a_fog_view_reported_unchanged_equals_the_view_held() {
    use aoe_core::WorldPosition;
    let (mut world, scout) = GameWorld::default_with_village(Seed(7));
    let player = world.unit(scout).unwrap().player;
    let home = world.unit(scout).unwrap().position.tile_floor();
    let regions = [
        TileRect::from_xywh(home.x - 40, home.y - 40, 80, 80),
        TileRect::from_xywh(home.x + 60, home.y - 20, 64, 64),
        TileRect::from_xywh(0, 0, 48, 48),
    ];
    let view = |world: &GameWorld, rect| {
        (
            world.visibility_tiles(player, rect),
            world.vision_overview(player),
        )
    };
    let mut held = regions.map(|rect| (world.player_vision_revision(player), view(&world, rect)));
    let (mut skipped, mut rebuilt) = (0, 0);
    let away = WorldPosition::from_tile_center(TileCoord::new(home.x + 70, home.y)).unwrap();
    world.issue_move(scout, away).unwrap();
    for tick in 0..600 {
        if tick == 300 {
            let back = WorldPosition::from_tile_center(home).unwrap();
            world.issue_move(scout, back).unwrap();
        }
        world.advance();
        let revision = world.player_vision_revision(player);
        for (rect, (since, content)) in regions.iter().zip(held.iter_mut()) {
            let now = view(&world, *rect);
            if world.fog_changed_since(player, *rect, *since) {
                rebuilt += 1;
                *since = revision;
                *content = now;
            } else {
                assert_eq!(*content, now, "tick {tick} {rect:?}");
                skipped += 1;
            }
        }
    }
    assert!(
        skipped > 100 && rebuilt > 10,
        "{skipped} skipped, {rebuilt} rebuilt"
    );
}

#[test]
fn the_state_census_counts_contact_watch_and_movers() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    let at = |x, y| aoe_core::WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let attacker = world.spawn_militia(PlayerId(0), at(100, 100)).unwrap();
    let near = world.spawn_militia(PlayerId(1), at(110, 100)).unwrap();
    // Same chunk neighbourhood, beyond the narrow 16 tiles.
    world.spawn_militia(PlayerId(1), at(100, 130)).unwrap();
    // No threat around it: two idle units of different players.
    world.spawn_militia(PlayerId(2), at(200, 200)).unwrap();
    world.spawn_militia(PlayerId(3), at(201, 200)).unwrap();
    world.issue_attack(PlayerId(0), attacker, near).unwrap();
    world.set_human_views(&[crate::HumanView {
        player: PlayerId(0),
        region: TileRect::from_xywh(90, 90, 20, 20),
        unit_zoom: true,
    }]);
    let census = world.state_census();
    assert_eq!((census.units, census.threats), (5, 1));
    assert_eq!((census.contact_simple, census.contact_narrow), (3, 2));
    // The view plus its 16-tile margin holds the attacker and the near enemy.
    assert_eq!(census.watched, 2);
    assert_eq!(census.movers, 1);
    assert_eq!((census.villagers, census.fighters), (0, 5));
    // No route navigation here: nothing waits for a search.
    assert_eq!((census.waiting, census.wait_p95_ticks), (0, 0));
    assert_eq!(census.wait_p95_requester, None);
    assert_eq!((census.commuters, census.commuters_unwatched), (0, 0));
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

#[test]
fn sight_in_the_margin_watches_the_whole_view_and_preserves_zoom_grace() {
    let config = WorldConfig::new(256, 256, Seed(5)).expect("map");
    let mut world = GameWorld::new(config).expect("world");
    let view = crate::HumanView {
        player: PlayerId(0),
        region: TileRect::from_xywh(96, 96, 16, 16),
        unit_zoom: true,
    };
    let observer = world.allocate_entity_id().expect("scout");
    let far_corner = TileCoord::new(111, 111);
    // The margin ends at 128, exclusive. One page beyond cannot wake it.
    world.update_observer(observer, Some((view.player, TileCoord::new(128, 128), 0)));
    world.set_human_views(&[view]);
    assert!(!world.watched_tile(far_corner));
    world.update_observer(observer, Some((view.player, TileCoord::new(80, 80), 0)));
    world.set_human_views(&[view]);
    assert!(world.watched_tile(far_corner));
    world.set_human_views(&[crate::HumanView {
        unit_zoom: false,
        ..view
    }]);
    world.tick.0 = world.config.ticks(40);
    assert!(world.watched_tile(far_corner));
    world.tick.0 = world.config.ticks(200);
    assert!(!world.watched_tile(far_corner));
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

/// The watched set of #1370 B1: the provinces of a view's chunks and the
/// ring around them, and every province where a person's unit fights.
#[test]
fn the_watched_provinces_are_the_views_ring_and_the_persons_fights() {
    use aoe_map::{CHUNK_TILES, ChunkRun, Province, ProvinceAtlas};
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    let across = 256 / CHUNK_TILES;
    // One province per chunk, numbered by chunk.
    world.install_provinces(ProvinceAtlas {
        side: 256,
        provinces: (0..across * across)
            .map(|chunk| {
                let corner =
                    TileCoord::new(chunk % across * CHUNK_TILES, chunk / across * CHUNK_TILES);
                Province {
                    id: chunk as u64,
                    area: (CHUNK_TILES * CHUNK_TILES) as u32,
                    centre: corner,
                    seat: corner,
                    harbour: None,
                    terrain: Default::default(),
                    resources: Default::default(),
                    runs: vec![ChunkRun {
                        chunk: chunk as u32,
                        start: 0,
                        len: (CHUNK_TILES * CHUNK_TILES) as u16,
                    }],
                    neighbors: Vec::new(),
                }
            })
            .collect(),
    });
    let at = |x, y| aoe_core::WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    world.set_human_seats(&[PlayerId(0)]);
    world.set_human_views(&[crate::HumanView {
        player: PlayerId(0),
        region: TileRect::from_xywh(40, 40, 16, 16),
        unit_zoom: true,
    }]);
    // A fight of the person's far from the view, and one between two others.
    let ours = world.spawn_militia(PlayerId(0), at(200, 200)).unwrap();
    let theirs = world.spawn_militia(PlayerId(1), at(201, 200)).unwrap();
    world.issue_attack(PlayerId(0), ours, theirs).unwrap();
    let a = world.spawn_militia(PlayerId(2), at(140, 20)).unwrap();
    let b = world.spawn_militia(PlayerId(3), at(141, 20)).unwrap();
    world.issue_attack(PlayerId(2), a, b).unwrap();
    world.spawn_militia(PlayerId(2), at(45, 45)).unwrap();
    let watched = world.watched_provinces();
    let ring: Vec<u64> = (0..3)
        .flat_map(|cy| (0..3).map(move |cx| (cy * across + cx) as u64))
        .collect();
    let fight = (200 / CHUNK_TILES * across + 200 / CHUNK_TILES) as u64;
    assert_eq!(
        watched.iter().copied().collect::<Vec<_>>(),
        ring.iter().copied().chain([fight]).collect::<Vec<_>>()
    );
    // The two in the person's fight and the one in view are in detail; the
    // fight between two others, far from any view, would be a group.
    let census = world.state_census();
    assert_eq!((census.units, census.in_watched_province), (5, 3));
}

#[test]
fn one_report_per_sector_but_actual_discs_for_the_owning_person() {
    use super::TileVisibility::Visible;
    use aoe_core::EntityId;
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(21)).unwrap()).unwrap();
    let (a, b) = (PlayerId(0), PlayerId(1));
    let seat_edge = TileCoord::new(96, 100);
    let at = TileCoord::new(100, 100);
    let (u, v) = (EntityId(1024), EntityId(1025));
    w.set_human_seats(&[b]);
    w.update_observer(u, Some((a, at, 4)));
    let work = w.vision_storage(a).2;
    w.update_observer(v, Some((a, TileCoord::new(101, 100), 4)));
    assert_eq!(w.vision_storage(a).2, work);
    assert_eq!(w.shared_scout_reports(), 1);
    assert_ne!(w.visibility(a, seat_edge), Visible);
    assert_ne!(w.visibility(b, seat_edge), Visible);
    w.update_observer(v, Some((a, TileCoord::new(112, 100), 4)));
    assert_eq!(w.visibility(a, at), Visible);
    w.set_human_seats(&[a]);
    assert_eq!(w.visibility(a, seat_edge), Visible);
    w.set_human_seats(&[b]);
    assert_ne!(w.visibility(a, seat_edge), Visible);
    w.update_observer(u, None);
    assert_ne!(w.visibility(a, at), Visible);
    w.update_observer(v, None);
    assert_eq!(w.vision_storage(a).1, 0);
}

#[test]
fn a_hole_cut_from_a_view_leaves_each_other_tile_once() {
    let view = TileRect::from_xywh(4, 4, 8, 6);
    for y in 0..14 {
        for x in 0..16 {
            for (width, height) in [(1, 1), (3, 9), (8, 6), (12, 2)] {
                let hole = TileRect::from_xywh(x, y, width, height);
                let left = super::views::without(&[view], hole);
                for tile in (0..320).map(|n| TileCoord::new(n % 20, n / 20)) {
                    let times = left.iter().filter(|part| part.contains(tile)).count();
                    let kept = view.contains(tile) && !hole.contains(tile);
                    assert_eq!(times, usize::from(kept), "{hole:?} at {tile:?}");
                }
            }
        }
    }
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
fn shared_watchers_stay_sorted_and_shrink_to_the_owner() {
    use super::watchers::Watchers;
    let owner = aoe_core::PlayerId(6);
    let mut list = Watchers::One([owner]);
    assert_eq!(list.storage_bytes(), 0);
    let mut all = std::collections::BTreeSet::from([owner]);
    for id in [6, 9, 0, 9, 3, 5, 6, 1, 2, 4, u16::MAX] {
        let player = aoe_core::PlayerId(id);
        assert_eq!(list.insert(player), all.insert(player));
        assert!(list.iter().eq(&all));
        assert!(list.contains(&player));
    }
    assert!(list.storage_bytes() >= all.len() * size_of::<aoe_core::PlayerId>());
    for id in [3, 9, 9, 1, 2, 0, 4, 5, u16::MAX] {
        let player = aoe_core::PlayerId(id);
        list.remove(&player);
        all.remove(&player);
        assert!(list.iter().eq(&all));
    }
    assert_eq!(list.storage_bytes(), 0);
    assert!(list.contains(&owner));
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
