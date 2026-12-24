use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig, WorldPosition};

#[test]
fn minimap_counts_every_actor_independent_of_order() {
    let actors = (0..70000).map(|i| (42, PlayerId((i % 3) as u16), 1));
    let expected = vec![
        (42, PlayerId(0), 23334),
        (42, PlayerId(1), 23333),
        (42, PlayerId(2), 23333),
    ];
    assert_eq!(layers(actors.clone(), std::iter::empty())[0], expected);
    assert_eq!(layers(actors.rev(), std::iter::empty())[0], expected);
}

#[test]
fn a_marching_file_counts_as_many_soldiers_on_the_minimap() {
    let actors = [
        (25, PlayerId(0), 8),
        (25, PlayerId(1), 5),
        (25, PlayerId(0), 2),
    ];
    let buildings = [(25, PlayerId(0), 1)];
    let [units, sites] = layers(actors.into_iter(), buildings.into_iter());
    assert_eq!(units, [(25, PlayerId(0), 10), (25, PlayerId(1), 5)]);
    assert_eq!(sites, buildings);
}

#[test]
fn minimap_uses_world_sight_for_both_layers() {
    let mut world = GameWorld::new(WorldConfig::new(1024, 1024, Seed(7)).unwrap()).unwrap();
    for (player, x) in [(PlayerId(0), 20), (PlayerId(0), 800), (PlayerId(1), 950)] {
        let at = WorldPosition::from_tile_center(TileCoord::new(x, 20)).unwrap();
        world.spawn_unit(player, at).unwrap();
        world
            .place_town_center(player, TileCoord::new(x, 40))
            .unwrap();
    }
    world.advance();
    for (disabled, expected) in [(false, 2), (true, 3)] {
        world.set_fog_disabled(disabled);
        let GameplayServerMessage::Minimap {
            units,
            buildings,
            forces,
        } = overview(&world, PlayerId(0))
        else {
            unreachable!()
        };
        // The one foreign man is reported only where he is seen; own men never are.
        assert_eq!(forces.len(), expected - 2);
        for layer in [units, buildings] {
            assert_eq!(layer.len(), expected);
            assert_eq!(layer[1].0 % 256, 200);
        }
    }
}

#[test]
fn minimap_does_not_make_one_town_from_two_players() {
    let mut world = GameWorld::new(WorldConfig::new(16384, 16384, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    for player in [PlayerId(0), PlayerId(1)] {
        for x in [10, 20, 30] {
            world
                .place_town_center(player, TileCoord::new(x, 10 + i32::from(player.0) * 10))
                .unwrap();
        }
    }
    let GameplayServerMessage::Minimap { buildings, .. } = overview(&world, PlayerId(0)) else {
        unreachable!()
    };
    assert_eq!(buildings, [(0, PlayerId(0), 3), (0, PlayerId(1), 3)]);
}

#[test]
fn minimap_overflow_keeps_both_owners_in_every_coarse_cell() {
    let actors = (0..=u16::MAX).flat_map(|cell| [(cell, PlayerId(0), 1), (cell, PlayerId(1), 1)]);
    let [entries, buildings] = layers(
        actors,
        [(0, PlayerId(0), 1), (257, PlayerId(0), 1)].into_iter(),
    );
    assert_eq!(buildings, [(257, PlayerId(0), 2)]);
    assert_eq!(entries.len(), 128 * 128 * 2);
    for pair in entries.as_chunks::<2>().0 {
        let cell = pair[0].0;
        assert_eq!(*pair, [(cell, PlayerId(0), 4), (cell, PlayerId(1), 4)]);
    }
}

#[test]
fn forces_report_the_commonest_kind_and_keep_civilians_apart() {
    let [us, them] = [PlayerId(1), PlayerId(2)];
    let men = [
        (7, us, UnitKind::Archer),
        (7, us, UnitKind::Villager),
        (7, us, UnitKind::Militia),
        (7, us, UnitKind::Archer),
        (7, them, UnitKind::Militia),
        (9, us, UnitKind::Villager),
    ];
    let expected = [
        (7, us, UnitKind::Archer, 3),
        (7, us, UnitKind::Villager, 1),
        (7, them, UnitKind::Militia, 1),
        (9, us, UnitKind::Villager, 1),
    ];
    let men = men.map(|(cell, owner, kind)| (cell, owner, kind, 1));
    assert_eq!(forces(&men), expected);
    let mut reversed = men;
    reversed.reverse();
    assert_eq!(forces(&reversed), expected);
    let mut file = men;
    file[2].3 = 10;
    assert_eq!(forces(&file)[0], (7, us, UnitKind::Militia, 12));
}
