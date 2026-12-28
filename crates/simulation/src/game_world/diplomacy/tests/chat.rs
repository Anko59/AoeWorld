use super::*;
use aoe_core::{MatchChatAudience, MatchChatBody};

fn send(
    world: &mut GameWorld,
    player: PlayerId,
    audience: MatchChatAudience,
    text: &str,
) -> Result<(), EconomyError> {
    let body =
        MatchChatBody::parse(text, false).unwrap_or_else(|| MatchChatBody::Text(text.to_owned()));
    world.send_match_chat(player, audience, body)
}

#[test]
fn ally_chat_uses_the_audience_at_send_time_and_private_chat_reaches_an_enemy() {
    let mut world = world();
    let outsider = PlayerId(2);
    world.introduce(FIRST, outsider);
    world
        .insert_building(
            outsider,
            BuildingKind::TownCenter,
            TileRect::from_xywh(100, 30, 4, 4),
            true,
        )
        .unwrap();
    world
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Ally)
        .unwrap();
    send(
        &mut world,
        FIRST,
        MatchChatAudience::Allies,
        "Meet at the bridge",
    )
    .unwrap();
    let team = world.match_chat_log(FIRST).next().unwrap();
    assert_eq!(team.from, FIRST);
    assert_eq!(team.audience, MatchChatAudience::Allies);
    assert_eq!(world.match_chat_log(SECOND).next(), Some(team));
    assert!(world.match_chat_log(outsider).next().is_none());

    send(
        &mut world,
        outsider,
        MatchChatAudience::Private(FIRST),
        "Can we make peace?",
    )
    .unwrap();
    let whisper = world.match_chat_log(outsider).next().unwrap();
    assert_eq!(whisper.from, outsider);
    assert_eq!(whisper.audience, MatchChatAudience::Private(FIRST));
    assert_eq!(world.match_chat_log(FIRST).last(), Some(whisper));
    assert_eq!(world.match_chat_log(SECOND).count(), 1);

    world
        .set_diplomatic_stance(FIRST, outsider, DiplomaticStance::Ally)
        .unwrap();
    world
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Enemy)
        .unwrap();
    assert_eq!(world.match_chat_log(outsider).count(), 1);
    assert_eq!(world.match_chat_log(SECOND).count(), 1);
    assert_eq!(world.match_chat_messages_sent(), 2);
}

#[test]
fn numeric_resource_taunts_request_tribute_only_from_the_addressee_when_allied() {
    use aoe_core::DiplomacyMessage;
    for (number, resource) in [
        (3, ResourceKind::Food),
        (4, ResourceKind::Wood),
        (5, ResourceKind::Gold),
        (6, ResourceKind::Stone),
    ] {
        let mut world = world();
        let private = MatchChatAudience::Private(SECOND);
        send(&mut world, FIRST, private, &number.to_string()).unwrap();
        assert_eq!(
            world.match_chat_log(SECOND).next().unwrap().body,
            MatchChatBody::Taunt(number)
        );
        assert!(world.diplomacy_log(SECOND).is_empty());
        world
            .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Ally)
            .unwrap();
        send(&mut world, FIRST, private, &number.to_string()).unwrap();
        assert!(matches!(
            world.diplomacy_log(SECOND).last().unwrap().message,
            DiplomacyMessage::RequestTribute { resource: kind, .. } if kind == resource
        ));
    }
}

#[test]
fn invalid_chat_is_rejected_without_deliveries_or_counters() {
    let mut world = world();
    for (audience, text) in [
        (MatchChatAudience::Allies, "   "),
        (MatchChatAudience::Allies, "bad\u{0}text"),
        (MatchChatAudience::Private(FIRST), "Hello"),
        (MatchChatAudience::Private(PlayerId(99)), "Hello"),
    ] {
        assert!(send(&mut world, FIRST, audience, text).is_err());
    }
    let too_long = "é".repeat(aoe_core::MAX_MATCH_CHAT_TEXT_BYTES);
    assert!(send(&mut world, FIRST, MatchChatAudience::Allies, &too_long).is_err());
    assert!(world.match_chat_log(FIRST).next().is_none());
    assert!(world.match_chat_log(SECOND).next().is_none());
    assert_eq!(world.match_chat_messages_sent(), 0);
}

#[test]
fn a_numeric_alliance_request_can_be_sent_before_an_alliance_exists() {
    let mut world = world();
    send(&mut world, FIRST, MatchChatAudience::Private(SECOND), "/39").unwrap();
    let request = world.diplomacy_log(SECOND).last().unwrap();
    assert_eq!(request.from, FIRST);
    assert_eq!(
        request.message,
        aoe_core::DiplomacyMessage::RequestStance(DiplomaticStance::Ally)
    );
    assert_eq!(
        world.diplomatic_stance(FIRST, SECOND),
        DiplomaticStance::Enemy
    );
}

#[test]
fn chat_keeps_the_latest_messages_in_send_order() {
    let mut world = world();
    let retained = aoe_core::MAX_MATCH_CHAT as u64;
    for _ in 0..retained + 3 {
        send(&mut world, FIRST, MatchChatAudience::Everyone, "Hello").unwrap();
    }
    let expected: Vec<_> = (4..=retained + 3).collect();
    for player in [FIRST, SECOND] {
        let actual: Vec<_> = world.match_chat_log(player).map(|entry| entry.id).collect();
        assert_eq!(actual, expected);
    }
}

#[test]
fn chat_restore_preserves_each_audience_and_continues_message_ids() {
    let mut world = world();
    let outsider = PlayerId(2);
    world.introduce(FIRST, outsider);
    world
        .place_town_center(outsider, TileCoord::new(120, 80))
        .unwrap();
    world
        .set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Ally)
        .unwrap();
    send(&mut world, FIRST, MatchChatAudience::Allies, "Rally here").unwrap();
    send(
        &mut world,
        SECOND,
        MatchChatAudience::Private(FIRST),
        "I will cover you",
    )
    .unwrap();
    send(&mut world, FIRST, MatchChatAudience::Everyone, "Ready").unwrap();

    let snapshot = world.snapshot([0; 32]).unwrap();
    let bytes = postcard::to_allocvec(&snapshot).unwrap();
    let snapshot = postcard::from_bytes(&bytes).unwrap();
    let mut loaded = GameWorld::new(world.config()).unwrap();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    for seat in [FIRST, SECOND, outsider] {
        assert!(loaded.match_chat_log(seat).eq(world.match_chat_log(seat)));
    }
    assert_eq!(loaded.match_chat_log(outsider).count(), 1);
    send(
        &mut loaded,
        outsider,
        MatchChatAudience::Private(FIRST),
        "Good luck",
    )
    .unwrap();
    assert_eq!(loaded.match_chat_log(FIRST).last().unwrap().id, 4);
    assert_eq!(loaded.match_chat_messages_sent(), 4);
}

#[test]
fn private_chat_reaches_a_surrendered_seat_and_it_can_reply() {
    let mut world = world();
    world.set_diplomacy_ai_seats(&[SECOND]);
    let center = world
        .player_buildings_of(SECOND, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    let attacker = world.spawn_militia(FIRST, at(180, 40)).unwrap();
    world.resolve_hit(
        (attacker, FIRST),
        center,
        10_000,
        0,
        crate::DamageKind::Melee,
        &mut Vec::new(),
    );
    world.advance();
    assert_eq!(world.surrendered_to(SECOND), Some(FIRST));

    send(
        &mut world,
        FIRST,
        MatchChatAudience::Private(SECOND),
        "Well played",
    )
    .unwrap();
    assert_eq!(world.match_chat_log(SECOND).last().unwrap().from, FIRST);
    send(
        &mut world,
        SECOND,
        MatchChatAudience::Private(FIRST),
        "Thanks",
    )
    .unwrap();
    assert_eq!(world.match_chat_log(FIRST).last().unwrap().from, SECOND);
}
