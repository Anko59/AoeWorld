//! Last sightings survive a saved match without revealing later enemy changes.
use super::*;
use crate::{BuildingKind, TileVisibility};
use aoe_core::{TileRect, WorldPosition};

#[test]
fn saved_fog_retains_only_what_each_player_last_saw() {
    let mut saved = world();
    let viewer = PlayerId(0);
    let enemy = PlayerId(1);
    let third = PlayerId(2);
    let site = TileCoord::new(68, 64);
    let lost_site = TileCoord::new(68, 68);
    let house = saved
        .insert_building(
            enemy,
            BuildingKind::House,
            TileRect::from_xywh(68, 64, 2, 2),
            true,
        )
        .unwrap();
    let destroyed = saved
        .insert_building(
            enemy,
            BuildingKind::House,
            TileRect::from_xywh(68, 68, 2, 2),
            true,
        )
        .unwrap();
    let observer = WorldPosition::from_tile_center(TileCoord::new(67, 66)).unwrap();
    let scout = saved.spawn_unit(viewer, observer).unwrap();
    let other_scout = saved
        .spawn_unit(
            third,
            WorldPosition::from_tile_center(TileCoord::new(12, 12)).unwrap(),
        )
        .unwrap();
    saved.advance();
    let old_hp = saved.remembered_building(viewer, house).unwrap().hp;
    assert!(saved.remembered_building(viewer, destroyed).is_some());
    saved.remove_unit(scout);
    saved.advance();
    saved.building_mut(house).unwrap().hp -= 100;
    saved.remove_building(destroyed);
    saved.advance();
    assert_eq!(saved.visibility(viewer, site), TileVisibility::Explored);
    assert_eq!(
        saved.visibility(viewer, lost_site),
        TileVisibility::Explored
    );

    let (mut restored, _) = roundtrip(&saved, world());
    assert_eq!(restored.visibility(viewer, site), TileVisibility::Explored);
    assert_eq!(
        restored.visibility(viewer, lost_site),
        TileVisibility::Explored
    );
    assert_eq!(
        restored.remembered_building(viewer, house).unwrap().hp,
        old_hp
    );
    assert!(restored.remembered_building(viewer, destroyed).is_some());
    assert!(restored.building(destroyed).is_none());
    assert!(restored.unit(other_scout).is_some());
    assert!(restored.remembered_building(third, house).is_none());
    assert!(restored.remembered_building(third, destroyed).is_none());

    assert!(restored.building(house).unwrap().hp < old_hp);
    restored.spawn_unit(viewer, observer).unwrap();
    restored.advance();
    assert_eq!(
        restored.remembered_building(viewer, house).unwrap().hp,
        restored.building(house).unwrap().hp
    );
    assert!(restored.remembered_building(viewer, destroyed).is_none());
}

#[test]
fn saved_fog_keeps_what_each_player_last_knew_of_resources() {
    let (mut saved, _) = flat();
    let (package, pages, water) = crate::game_world::tests::economy::fixture::flat_fixture(false);
    let generator = package
        .generator_with_environment(pages, water, Vec::new(), Vec::new())
        .unwrap();
    let mut found = None;
    'search: for cy in 0..8 {
        for cx in 0..8 {
            for node in generator.chunk(cx, cy).unwrap().resources {
                if node.kind != aoe_map::ResourceKind::Wood {
                    continue;
                }
                let tile = TileCoord::new(node.tile.x + 1, node.tile.y);
                if let Ok(at) = WorldPosition::from_tile_center(tile)
                    && let Ok(id) = saved.spawn_villager(PlayerId(0), at)
                {
                    found = Some((node, id));
                    break 'search;
                }
            }
        }
    }
    let (node, watcher) = found.expect("wood with a free neighbour tile");
    saved.deplete_resource(node.id, 5).unwrap();
    let seen = node.initial_amount - 5;
    saved.kill_unit(saved.lookup[&watcher]);
    // Chopped further while nobody of the player looks.
    saved.deplete_resource(node.id, 7).unwrap();
    assert_eq!(
        saved.known_resource_amounts(PlayerId(0)),
        vec![(node.id, seen)]
    );

    let (restored, _) = roundtrip(&saved, flat().0);
    assert_eq!(
        restored.known_resource_amounts(PlayerId(0)),
        vec![(node.id, seen)],
        "the player still remembers the amount last seen, not the live one"
    );
    assert!(restored.known_resource_amounts(PlayerId(1)).is_empty());
}

/// The part of a game's hash that says what each player sees and remembers.
fn sight(world: &GameWorld) -> blake3::Hash {
    let mut hash = blake3::Hasher::new();
    world.vision.update_hash(&mut hash);
    hash.finalize()
}

#[test]
fn a_game_without_fog_and_its_save_remember_the_same_buildings() {
    let mut saved = world();
    let owner = PlayerId(0);
    let mut house = |player, x| {
        let ground = TileRect::from_xywh(x, 64, 2, 2);
        saved
            .insert_building(player, BuildingKind::House, ground, true)
            .unwrap()
    };
    let own = house(owner, 64);
    let enemy = house(PlayerId(1), 68);
    let observer = WorldPosition::from_tile_center(TileCoord::new(67, 67)).unwrap();
    saved.spawn_unit(owner, observer).unwrap();
    saved.advance();
    assert!(saved.remembered_building(owner, enemy).is_some());
    let hp = saved.remembered_building(owner, own).unwrap().hp;
    saved.set_fog_disabled(true);
    // Without fog no memory is refreshed, not even of the owner's own house.
    saved.building_mut(own).unwrap().hp -= 100;
    saved.advance();
    assert_eq!(saved.remembered_building(owner, own).unwrap().hp, hp);

    let (mut restored, _) = roundtrip(&saved, world());
    assert!(restored.fog_disabled());
    assert_eq!(sight(&restored), sight(&saved), "as loaded");
    for world in [&mut saved, &mut restored] {
        world.remove_building(enemy);
        world.advance();
    }
    assert_eq!(sight(&restored), sight(&saved), "after a building fell");
    for world in [&mut saved, &mut restored] {
        world.set_fog_disabled(false);
        world.advance();
        assert!(world.remembered_building(owner, enemy).is_none());
        assert_eq!(world.remembered_building(owner, own).unwrap().hp, hp - 100);
    }
    assert_eq!(sight(&restored), sight(&saved), "once the fog is back");
}
