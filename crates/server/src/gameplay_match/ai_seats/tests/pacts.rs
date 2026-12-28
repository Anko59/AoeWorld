use super::super::program::refuse_pact;
use super::*;
use aoe_core::DiplomaticStance;
use aoe_protocol::{DiplomacyMessage, GameplayClientMessage as M};
use std::collections::BTreeSet;

fn ally(sequence: u64, player: PlayerId) -> M {
    M::DiplomacyOrder {
        sequence,
        player,
        stance: DiplomaticStance::Ally,
    }
}

#[test]
fn deals_cannot_bypass_family_restrictions() {
    let own = PlayerId(0);
    let kin = PlayerId(1);
    let stranger = PlayerId(2);
    let deal = |player| M::DealOrder {
        sequence: 1,
        player,
        action: aoe_core::DealAction::Offer(aoe_core::DealTerms {
            truce_seconds: 60,
            ..Default::default()
        }),
    };
    let query = M::DealOrder {
        sequence: 2,
        player: kin,
        action: aoe_core::DealAction::Seats,
    };
    let mut listing = query.clone();
    refuse_pact(&mut listing, own, &BTreeSet::from([kin]));
    assert_eq!(listing, query);
    for (target, expected) in [(kin, own), (stranger, stranger)] {
        let mut order = deal(target);
        refuse_pact(&mut order, own, &BTreeSet::from([kin]));
        assert_eq!(order, deal(expected));
    }
}

#[tokio::test]
async fn a_barred_realm_stays_an_enemy_and_the_asker_still_learns_that_it_plays() {
    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    let (own, kin, stranger) = (PlayerId(0), PlayerId(1), PlayerId(2));
    game.world.write().await.introduce(own, kin);
    game.world.write().await.introduce(own, stranger);
    let (tx, mut rx) = tokio::sync::mpsc::channel(16);
    let (session, _) = game.register(None, tx).await;
    let barred = BTreeSet::from([kin]);
    let peace = M::DiplomacyMessageOrder {
        sequence: 2,
        player: kin,
        message: DiplomacyMessage::RequestStance(DiplomaticStance::Neutral),
    };
    for mut message in [
        ally(1, kin),
        peace,
        ally(3, PlayerId(99)),
        ally(4, stranger),
    ] {
        refuse_pact(&mut message, own, &barred);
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
    let (yes, no) = (
        CommandResult::Accepted,
        CommandResult::RejectedInvalidTarget,
    );
    assert_eq!(verdicts, [(1, yes), (2, no), (3, no), (4, yes)]);
    let world = game.world.read().await;
    assert_eq!(world.diplomatic_stance(own, kin), DiplomaticStance::Enemy);
    assert!(world.alliance_requests(kin).next().is_none());
    assert!(world.alliance_requests(stranger).next().is_some());
}

#[test]
fn seats_of_one_family_are_barred_and_without_pacts_all_are() {
    let seat = |families: &[&str], pacts| SeatProgram {
        command: Vec::new(),
        answer_limit: Duration::from_secs(1),
        families: families.iter().map(|&f| f.to_owned()).collect(),
        pacts,
    };
    let mixed = seat(&["a", "b"], true);
    assert!(mixed.barred_from(&mixed) && mixed.barred_from(&seat(&["b"], true)));
    assert!(!mixed.barred_from(&seat(&["c"], true)));
    assert!(mixed.barred_from(&seat(&["c"], false)) && seat(&[], false).barred_from(&mixed));
}

#[tokio::test]
async fn tournament_roll_call_does_not_send_a_request_on_first_contact() {
    use crate::gameplay_match::ai_seats::SteppedSeats;
    use aoe_ai::levels::{Entry, Level, Play};
    use aoe_sdk::program::{Orders, Player};
    struct RollCall;
    impl Player for RollCall {
        fn decide(&mut self, _: &aoe_sdk::World, _: &[Event], orders: &mut Orders) {
            orders.send(Order::Diplomacy {
                player: PlayerId(0),
                stance: DiplomaticStance::Ally,
            });
            orders.send(Order::Deal {
                player: PlayerId(0),
                action: aoe_core::DealAction::Offer(aoe_core::DealTerms {
                    stance: Some(DiplomaticStance::Ally),
                    ..Default::default()
                }),
            });
        }
    }
    static PROBE: Entry = Entry {
        level: Level::Light,
        id: "roll",
        name: "Roll call",
        family: Some("roll"),
        rating: 1500.0,
        uncertainty: 1.0,
        play: Play::Pool {
            decision_hz: 2.0,
            make: || Box::new(RollCall),
        },
    };
    let state = ai_test_state(7).await;
    let game = state.gameplay.read().await.clone();
    game.choose_ai(&[Some(&PROBE), Some(&PROBE)]).await;
    let human = PlayerId(0);
    let mut seats = SteppedSeats::new(&state, &game).await;
    let mut world = game.world.write().await;
    assert!(world.has_met(PlayerId(1), PlayerId(2)));
    assert!(!world.has_met(human, PlayerId(2)));
    world.introduce(human, PlayerId(1));
    let hz = world.config().tick_hz;
    drop(world);
    let gap = AiConfig::default().diplomacy_recipient_interval_seconds * u64::from(hz);
    for tick in 0..gap + u64::from(hz) * 4 {
        seats.before_tick(&game).await.unwrap();
        game.tick().await;
        if tick < gap {
            assert!(game.world.read().await.open_deals(human).next().is_none());
            assert!(
                game.world
                    .read()
                    .await
                    .alliance_requests(human)
                    .next()
                    .is_none()
            );
        }
    }
    let world = game.world.read().await;
    assert_eq!(
        world.alliance_requests(human).collect::<Vec<_>>(),
        [PlayerId(1)]
    );
    assert_eq!(world.diplomacy_log(human).len(), 1);
}
