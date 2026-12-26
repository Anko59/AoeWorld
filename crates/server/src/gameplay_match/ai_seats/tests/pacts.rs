use super::*;

#[tokio::test]
async fn a_program_without_pacts_stays_an_enemy_and_still_learns_who_plays() {
    use super::super::program::refuse_pact;
    use aoe_core::DiplomaticStance;
    use aoe_protocol::{DiplomacyMessage, GameplayClientMessage as M};

    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    let (own, other) = (PlayerId(0), PlayerId(1));
    let (tx, mut rx) = tokio::sync::mpsc::channel(16);
    let (session, _) = game.register(None, tx).await;
    let asked = [
        M::DiplomacyOrder {
            sequence: 1,
            player: other,
            stance: DiplomaticStance::Ally,
        },
        M::DiplomacyMessageOrder {
            sequence: 2,
            player: other,
            message: DiplomacyMessage::RequestStance(DiplomaticStance::Neutral),
        },
        M::DiplomacyOrder {
            sequence: 3,
            player: PlayerId(99),
            stance: DiplomaticStance::Ally,
        },
    ];
    for mut message in asked {
        refuse_pact(&mut message, own);
        game.dispatch_client_message(session, message).await;
    }
    game.tick().await;
    let mut verdicts = Vec::new();
    while let Ok(message) = rx.try_recv() {
        if let GameplayServerMessage::CommandAck {
            sequence, result, ..
        } = message
        {
            verdicts.push((sequence, result));
        }
    }
    let no = CommandResult::RejectedInvalidTarget;
    assert_eq!(verdicts, [(1, CommandResult::Accepted), (2, no), (3, no)]);
    let world = game.world.read().await;
    assert_eq!(world.diplomatic_stance(own, other), DiplomaticStance::Enemy);
    assert!(world.alliance_requests(other).next().is_none());
}
