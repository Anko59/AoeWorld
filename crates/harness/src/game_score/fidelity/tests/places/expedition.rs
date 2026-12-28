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
