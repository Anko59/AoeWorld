use super::*;
use crate::game_score::fidelity::landing::expedition::launch;

#[test]
fn two_loaded_transports_land_on_a_real_channel() {
    let (mut world, west, east, y) = GameWorld::landing_fixture();
    let boat = world
        .spawn_kind(
            PlayerId(0),
            UnitKind::FishingShip,
            centre(TileCoord::new(west + 1, y)),
        )
        .unwrap();
    world.start_match_statistics(None);
    let mut landing = launch(
        &mut world,
        PlayerId(0),
        PlayerId(1),
        TileCoord::new(east + 3, y),
        boat,
        &[],
    )
    .unwrap();
    assert_eq!(landing.armies[0].len(), 24);
    assert_eq!(world.loaded_transports().map(|(_, n)| n).sum::<usize>(), 24);
    for second in 1..=90 {
        landing.orders(&mut world);
        for _ in 0..world.config().tick_hz {
            world.advance();
        }
        if landing.look(&world, second) {
            break;
        }
    }
    let mut figures = std::collections::BTreeMap::new();
    landing.figures(&mut world, |id, value| {
        figures.insert(id.to_owned(), value);
    });
    assert!(figures["landed"] > 0.0);
    assert_eq!(figures["ships"], 0.0);
}

#[test]
fn the_invading_realm_needs_no_existing_army() {
    let mut world = plain();
    world
        .initialize_village(PlayerId(0), TileCoord::new(192, 192))
        .unwrap();
    stand(&mut world, PlayerId(0), TileCoord::new(198, 220), 6);
    world
        .spawn_kind(
            PlayerId(1),
            UnitKind::Villager,
            centre(TileCoord::new(72, 72)),
        )
        .unwrap();
    let marker = world
        .spawn_kind(
            PlayerId(0),
            UnitKind::Villager,
            centre(TileCoord::new(212, 192)),
        )
        .unwrap();
    let mut source = game(&world, NO_MAP);
    // The dry test map has no water. Mark the boat in the snapshot for selection alone.
    source
        .world
        .units
        .iter_mut()
        .find(|u| u.unit.id == marker)
        .unwrap()
        .unit
        .kind = UnitKind::FishingShip;
    let found = source.expeditions();
    assert_eq!(found.len(), 1);
    assert!(matches!(
        found[0].cast,
        Cast::Expedition(PlayerId(0), PlayerId(1), _, _, _)
    ));
    source.people.push(PlayerId(1));
    assert!(source.expeditions().is_empty());
}
