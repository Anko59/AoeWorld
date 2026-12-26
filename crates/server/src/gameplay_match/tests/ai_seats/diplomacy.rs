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
    game.choose_ai(&[ai, ai]);
    let mut seats = SteppedSeats::new(&state, &game).await;
    assert_eq!(seats.len(), 2);
    let human = PlayerId(0);
    let first = PlayerId(1);
    let second = PlayerId(2);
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
