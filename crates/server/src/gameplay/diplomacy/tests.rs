use super::*;
use aoe_core::{Seed, TileCoord};
use aoe_simulation::TileVisibility;

#[tokio::test]
async fn human_flare_view_is_allied_without_revealing_the_signalled_tile() {
    let player = PlayerId(0);
    let ally = PlayerId(1);
    let tile = TileCoord::new(240, 240);
    let service = super::super::GameplayService::diplomacy_demo(Seed(7), true).unwrap();
    let mut world = service.world.write().await;
    world
        .set_diplomatic_stance(ally, player, DiplomaticStance::Ally)
        .unwrap();
    assert_eq!(
        super::super::commands::apply(
            &mut world,
            ally,
            super::super::PendingAction::AlliedFlare(tile),
        ),
        aoe_protocol::CommandResult::Accepted
    );
    let frame = view(&world, &service.slots, player, 4, false, None).unwrap();
    assert_eq!(frame.flares.len(), 1);
    assert_eq!((frame.flares[0].player, frame.flares[0].tile), (ally, tile));
    let ai_frame = view(&world, &service.slots, player, 4, true, None).unwrap();
    assert_eq!(ai_frame.flares, frame.flares);
    assert_eq!(world.visibility(player, tile), TileVisibility::Unexplored);

    world
        .set_diplomatic_stance(ally, player, DiplomaticStance::Enemy)
        .unwrap();
    let frame = view(&world, &service.slots, player, 4, false, None).unwrap();
    assert!(frame.flares.is_empty());
    assert!(
        view(&world, &service.slots, player, 4, true, None)
            .unwrap()
            .flares
            .is_empty()
    );
    let sender = view(&world, &service.slots, ally, 4, true, None).unwrap();
    assert_eq!(sender.flares, ai_frame.flares);
    aoe_protocol::encode_gameplay_server(&GameplayServerMessage::Diplomacy(sender)).unwrap();
}

#[tokio::test]
async fn viewer_receives_a_name_and_only_their_own_allies_market_positions() {
    let player = PlayerId(0);
    let ally = PlayerId(1);
    let service = super::super::GameplayService::diplomacy_demo(Seed(7), true).unwrap();
    let mut world = service.world.write().await;
    world
        .set_diplomatic_stance(player, ally, DiplomaticStance::Ally)
        .unwrap();
    let view = view(&world, &service.slots, player, 4, false, None).unwrap();
    assert_eq!(view.seats[1].name.as_deref(), Some("Lyon"));
    assert_eq!(view.stance(ally), DiplomaticStance::Ally);
    let tile = TileCoord::new(192, 192);
    assert_eq!(
        view.markets,
        [AlliedMarket {
            player: ally,
            tile,
            kind: aoe_protocol::BuildingKind::Market
        }]
    );
    assert!(view.tribute_market.is_some());
    // Allies share market positions, not vision (#2103): the tile stays unseen.
    assert_eq!(world.visibility(player, tile), TileVisibility::Unexplored);
    world
        .set_diplomatic_stance(player, ally, DiplomaticStance::Neutral)
        .unwrap();
    assert!(
        super::view(&world, &service.slots, player, 4, false, None)
            .unwrap()
            .markets
            .is_empty()
    );
    // Never seen while allied, so nothing is remembered after the split.
    assert_eq!(world.visibility(player, tile), TileVisibility::Unexplored);
}

#[tokio::test]
async fn ai_resubscription_clears_a_withdrawn_offer_but_keeps_its_chat_history() {
    let service = super::super::GameplayService::diplomacy_demo(Seed(7), false).unwrap();
    let human = PlayerId(0);
    let ai = PlayerId(1);
    service
        .world
        .write()
        .await
        .offer_alliance(human, ai)
        .unwrap();
    let (sender, mut receiver) = tokio::sync::mpsc::channel(64);
    let (session, _) = service
        .join_slot(service.slots[1].token, sender)
        .await
        .unwrap();
    let region = aoe_core::TileRect::from_xywh(0, 0, 256, 256);
    service.subscribe(session, 1, region, true).await;
    let mut diplomacy = None;
    while let Ok(message) = receiver.try_recv() {
        if let GameplayServerMessage::Diplomacy(view) = message {
            diplomacy = Some(view);
        }
    }
    assert_eq!(diplomacy.unwrap().seats[0].offer, AllianceOffer::Received);

    service
        .world
        .write()
        .await
        .set_diplomatic_stance(human, ai, DiplomaticStance::Neutral)
        .unwrap();
    service.subscribe(session, 2, region, true).await;
    while let Ok(message) = receiver.try_recv() {
        if let GameplayServerMessage::Diplomacy(view) = message {
            assert_eq!(view.revision, 2);
            assert_eq!(view.viewer, ai);
            assert!(view.seats.is_empty());
            assert_eq!(view.log.len(), 1);
            assert_eq!(
                view.log[0].message,
                aoe_protocol::DiplomacyMessage::Notice(
                    aoe_protocol::DiplomacyNotice::AllianceOffered
                )
            );
            return;
        }
    }
    panic!("AI retained the withdrawn alliance offer");
}

#[tokio::test]
async fn a_private_chat_frame_reaches_only_the_authenticated_sender_and_addressee() {
    use super::super::{GameplayService, PendingAction, SlotSetup};
    use aoe_core::{MatchChatAudience, MatchChatBody, WorldPosition};

    let (mut world, starts) = GameWorld::diplomacy_demo(Seed(7)).unwrap();
    let outsider = PlayerId(2);
    world
        .place_town_center(outsider, TileCoord::new(120, 60))
        .unwrap();
    let outsider_start = world
        .spawn_militia(
            outsider,
            WorldPosition::from_tile_center(TileCoord::new(125, 60)).unwrap(),
        )
        .unwrap();
    let slots = starts
        .into_iter()
        .chain([outsider_start])
        .enumerate()
        .map(|(index, primary_unit_id)| SlotSetup {
            player: PlayerId(index as u16),
            primary_unit_id,
            human: true,
        })
        .collect();
    let service = GameplayService::from_world_slots(world, slots, None, None);
    let mut world = service.world.write().await;
    let sender = PlayerId(0);
    let recipient = PlayerId(1);
    world.introduce(sender, recipient);
    world
        .set_diplomatic_stance(sender, outsider, DiplomaticStance::Ally)
        .unwrap();
    let result = super::super::commands::apply(
        &mut world,
        sender,
        PendingAction::MatchChat {
            audience: MatchChatAudience::Private(recipient),
            body: MatchChatBody::Text("Parley at the bridge".into()),
        },
    );
    assert_eq!(result, aoe_protocol::CommandResult::Accepted);
    let for_seat = |seat| view(&world, &service.slots, seat, 4, false, None).unwrap();
    let sender_view = for_seat(sender);
    let recipient_view = for_seat(recipient);
    assert_eq!(sender_view.chat, recipient_view.chat);
    assert_eq!(sender_view.chat[0].from, sender);
    assert_eq!(
        sender_view.chat[0].audience,
        MatchChatAudience::Private(recipient)
    );
    assert!(for_seat(outsider).chat.is_empty());
    let ai_view = view(&world, &service.slots, recipient, 4, true, None).unwrap();
    assert_eq!(ai_view.chat, recipient_view.chat);
    aoe_protocol::encode_gameplay_server(&GameplayServerMessage::Diplomacy(recipient_view))
        .unwrap();
}

#[test]
fn even_an_ai_with_no_allies_or_messages_sees_its_own_crown() {
    let (mut world, _) = GameWorld::default_with_village(Seed(11));
    let player = PlayerId(0);
    let (king, home) = world.king(player).unwrap();
    let capital = home.unwrap();
    for ai in [true, false] {
        let frame = view(&world, &[], player, 7, ai, None).unwrap();
        assert_eq!(
            frame.crown,
            Some(aoe_core::CrownState::Seated { king, capital })
        );
        assert!(!frame.defeated);
    }
    world.issue_ungarrison(player, capital, Some(king)).unwrap();
    let frame = view(&world, &[], player, 8, true, None).unwrap();
    assert!(
        matches!(frame.crown, Some(aoe_core::CrownState::Away { king: id, exile_at }) if id == king && exile_at > 0)
    );
}

#[tokio::test]
async fn both_peers_see_identical_terms_and_truce_and_no_hidden_towns() {
    use aoe_core::{DealAction::*, DealTerms};
    let (a, b) = (PlayerId(0), PlayerId(1));
    let game = super::super::GameplayService::diplomacy_demo(Seed(7), true).unwrap();
    let mut world = game.world.write().await;
    world.deal_order(a, b, Seats).unwrap();
    let terms = DealTerms {
        truce_seconds: 45,
        ..Default::default()
    };
    world.deal_order(a, b, Offer(terms.clone())).unwrap();
    let sender = view(&world, &game.slots, a, 1, false, None).unwrap();
    let receiver = view(&world, &game.slots, b, 1, true, None).unwrap();
    assert_eq!(sender.offers, receiver.offers);
    assert_eq!(receiver.offers[0].terms, terms);
    assert!(sender.seats_listed.unwrap().seats.is_empty());
    assert!(receiver.seats_listed.is_none());
    world
        .deal_order(
            b,
            a,
            Accept {
                offer: receiver.offers[0].id,
            },
        )
        .unwrap();
    for (viewer, other, ai) in [(a, b, false), (b, a, true)] {
        let frame = view(&world, &game.slots, viewer, 1, ai, None).unwrap();
        assert!(frame.offers.is_empty());
        assert_eq!(frame.truce_seconds(other), 45);
        aoe_protocol::encode_gameplay_server(&GameplayServerMessage::Diplomacy(frame)).unwrap();
    }
}

#[tokio::test]
async fn an_unseen_offer_never_reaches_a_person_and_sight_opens_both_inboxes() {
    use super::super::{GameplayService, PendingAction, commands};
    use aoe_protocol::CommandResult;
    let service = GameplayService::first_meeting_demo(Seed(7)).unwrap();
    let mut world = service.world.write().await;
    let (human, visitor) = (PlayerId(0), PlayerId(1));
    let ask = |world: &mut GameWorld| {
        commands::apply(
            world,
            visitor,
            PendingAction::Diplomacy {
                player: human,
                stance: DiplomaticStance::Ally,
            },
        )
    };
    assert_eq!(ask(&mut world), CommandResult::RejectedUnmetRealm);
    let frame = view(&world, &service.slots, human, 1, false, None).unwrap();
    assert!(frame.met.is_empty() && frame.log.is_empty());
    assert_eq!(frame.seats[1].offer, AllianceOffer::None);
    assert_eq!(frame.seats[1].name.as_deref(), Some("Lyon"));
    for _ in 0..400 {
        world.advance();
        if world.has_met(human, visitor) {
            break;
        }
    }
    assert_eq!(
        view(&world, &service.slots, visitor, 2, true, None)
            .unwrap()
            .met,
        [human]
    );
    assert_eq!(ask(&mut world), CommandResult::Accepted);
    let frame = view(&world, &service.slots, human, 2, false, None).unwrap();
    assert_eq!(frame.met, [visitor]);
    assert_eq!(frame.seats[1].offer, AllianceOffer::Received);
}
