use super::*;

/// Seed an unequal siege and then leave both realms to their own brains.
/// Nobody injects a diplomacy order, a reply, a stance or a truce.
#[tokio::test]
async fn two_computer_realms_trade_a_domain_for_peace_and_play_the_whole_truce() {
    use aoe_core::{PlayerId, TileCoord, WorldPosition};
    let state = match_state(7).await;
    let game = state.gameplay.read().await.clone();
    let (defender, attacker) = (PlayerId(1), PlayerId(2));
    let (town, hz) = {
        let mut world = game.world.write().await;
        let capital = world.king(defender).unwrap().1.unwrap();
        let tile = world.building(capital).unwrap().footprint.min;
        let places =
            (10..40).flat_map(|x| (10..40).map(move |y| TileCoord::new(tile.x + x, tile.y + y)));
        let town = places
            .filter_map(|at| world.place_town_center(defender, at).ok())
            .next()
            .unwrap();
        let pos = world.building(town).unwrap().footprint.min;
        for dy in 0..4 {
            let at =
                WorldPosition::from_tile_center(TileCoord::new(pos.x - 1, pos.y + dy)).unwrap();
            let soldier = world.spawn_militia(attacker, at).unwrap();
            world.issue_attack(attacker, soldier, town).unwrap();
        }
        (town, u64::from(world.config().tick_hz))
    };
    let mut seats = SteppedSeats::new(&state, &game).await;
    let mut made = None;
    for tick in 1..=610 * hz {
        seats.before_tick(&game).await.unwrap();
        game.tick().await;
        let world = game.world.read().await;
        if made.is_none() {
            if let Some(end) = world.truce_until(attacker, defender) {
                assert_eq!(world.building(town).unwrap().player, attacker);
                assert_eq!(world.deals_accepted(), 1);
                assert!(world.open_deals(defender).next().is_none());
                made = Some(end);
            }
            assert!(tick < 10 * hz, "the weaker realm did not make peace");
        }
        if let Some(end) = made {
            if world.tick().0 < end {
                assert_eq!(world.truce_until(attacker, defender), Some(end));
                assert!(!world.at_war(attacker, defender));
            } else {
                assert_eq!(world.truce_until(attacker, defender), None);
                return;
            }
        }
    }
    panic!("the agreed truce never ended");
}
