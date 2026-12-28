use super::*;

#[tokio::test]
async fn diplomacy_orders_reach_a_rust_seat_and_it_accepts_peaceful_offers() {
    a_seat_accepts_peaceful_offers(None).await;
}

#[tokio::test]
async fn a_tournament_winner_accepts_peaceful_offers_like_todays_ai() {
    use aoe_ai::levels::{LEVELS, usual};
    a_seat_accepts_peaceful_offers(usual(LEVELS)).await;
}

async fn a_seat_accepts_peaceful_offers(ai: Option<&'static aoe_ai::levels::Entry>) {
    use aoe_core::{DiplomaticStance, PlayerId};
    use aoe_protocol::{CommandResult, GameplayClientMessage, GameplayServerMessage};

    let state = match_state(7).await;
    let game = state.gameplay.read().await.clone();
    game.choose_ai(&[ai, ai]).await;
    let mut seats = SteppedSeats::new(&state, &game).await;
    assert_eq!(seats.len(), 2);
    let human = PlayerId(0);
    let first = PlayerId(1);
    let second = PlayerId(2);
    game.world.write().await.introduce(human, first);
    game.world.write().await.introduce(human, second);
    game.world
        .write()
        .await
        .set_diplomatic_stance(second, human, DiplomaticStance::Enemy)
        .unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::channel(16);
    let (session, _) = game.register(None, tx).await;
    for (sequence, player) in [(1, first), (2, second)] {
        game.dispatch_client_message(
            session,
            GameplayClientMessage::DiplomacyOrder {
                sequence,
                player,
                stance: DiplomaticStance::Ally,
            },
        )
        .await;
    }
    for _ in 0..80 {
        seats.before_tick(&game).await.unwrap();
        game.tick().await;
        if game.world.read().await.diplomatic_stance(human, first) == DiplomaticStance::Ally {
            break;
        }
    }
    let world = game.world.read().await;
    assert_eq!(
        world.diplomatic_stance(first, human),
        DiplomaticStance::Ally
    );
    assert_eq!(
        world.diplomatic_stance(second, human),
        DiplomaticStance::Enemy
    );
    assert!(world.alliance_requests(second).next().is_none());
    let mut verdicts = Vec::new();
    while let Ok(message) = rx.try_recv() {
        if let GameplayServerMessage::CommandAck {
            sequence, result, ..
        } = message
        {
            verdicts.push((sequence, result));
        }
    }
    assert_eq!(
        verdicts,
        [
            (1, CommandResult::Accepted),
            (2, CommandResult::RejectedInvalidTarget)
        ]
    );
}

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
