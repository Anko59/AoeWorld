use super::*;
use aoe_core::{DealAction, DealTerms, MatchChatAudience, MatchChatBody};

#[test]
fn strangers_can_only_broadcast_until_a_meeting() {
    let mut w = strangers();
    let text = || MatchChatBody::Text("Greetings".into());
    let peace = || {
        DealAction::Offer(DealTerms {
            truce_seconds: 300,
            ..Default::default()
        })
    };
    for (a, b) in [(FIRST, SECOND), (SECOND, FIRST)] {
        let no = Err(EconomyError::UnmetRealm);
        assert_eq!(w.declare_stance(a, b, DiplomaticStance::Neutral), no);
        assert_eq!(w.offer_alliance(a, b), no);
        assert_eq!(w.deal_order(a, b, peace()), no);
        assert_eq!(w.deal_order(a, b, DealAction::Seats), no);
        assert_eq!(
            w.send_tribute(a, b, EntityId(1), ResourceKind::Wood, 10),
            no
        );
        assert_eq!(
            w.send_match_chat(a, MatchChatAudience::Private(b), text()),
            no
        );
        assert_eq!(
            w.send_diplomacy(
                a,
                b,
                DiplomacyMessage::RequestStance(DiplomaticStance::Ally)
            ),
            no
        );
        assert!(w.diplomacy_log(b).is_empty());
        assert_eq!(w.alliance_requests(b).count(), 0);
        assert_eq!(w.open_deals(b).count(), 0);
        assert_eq!(w.match_chat_log(b).count(), 0);
    }
    w.send_match_chat(FIRST, MatchChatAudience::Everyone, text())
        .unwrap();
    assert_eq!(w.match_chat_log(SECOND).count(), 1);
    let visitor = w.spawn_villager(SECOND, at(38, 32)).unwrap();
    assert!(w.unit_visible_to(FIRST, visitor));
    w.send_match_chat(SECOND, MatchChatAudience::Private(FIRST), text())
        .unwrap();
    w.offer_alliance(FIRST, SECOND).unwrap();
    assert_eq!(w.alliance_requests(SECOND).next(), Some(FIRST));
    w.deal_order(SECOND, FIRST, peace()).unwrap();
}

#[test]
fn meetings_survive_lost_sight_and_a_save_without_spreading_to_allies() {
    let mut w = strangers();
    let third = PlayerId(2);
    w.place_town_center(third, TileCoord::new(90, 180)).unwrap();
    w.set_diplomatic_stance(SECOND, third, DiplomaticStance::Ally)
        .unwrap();
    assert!(w.has_met(third, SECOND));
    let scout = w.spawn_unit(FIRST, at(185, 32)).unwrap();
    w.issue_move(scout, at(130, 32)).unwrap();
    for _ in 0..500 {
        w.advance();
    }
    assert!(!w.unit_visible_to(SECOND, scout));
    let save = w.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(w.config()).unwrap();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    assert!(loaded.has_met(FIRST, SECOND) && loaded.has_met(SECOND, FIRST));
    assert!(!loaded.has_met(FIRST, third));
    loaded.set_fog_disabled(true);
    loaded.offer_alliance(FIRST, third).unwrap();
    loaded.set_fog_disabled(false);
    assert!(loaded.has_met(third, FIRST));
}

#[test]
fn a_new_building_in_sight_and_a_new_look_at_stationary_units_both_count() {
    let mut w = strangers();
    w.spawn_unit(FIRST, at(120, 120)).unwrap();
    w.insert_building(
        SECOND,
        BuildingKind::House,
        TileRect::from_xywh(122, 120, 2, 2),
        true,
    )
    .unwrap();
    assert!(w.has_met(SECOND, FIRST));
    let mut w = strangers();
    w.spawn_villager(SECOND, at(120, 120)).unwrap();
    w.spawn_unit(FIRST, at(121, 120)).unwrap();
    assert!(w.has_met(FIRST, SECOND));
}

#[test]
fn an_attack_request_does_not_require_or_grant_the_ally_contact_with_its_target() {
    let mut w = strangers();
    let target = PlayerId(2);
    w.place_town_center(target, TileCoord::new(90, 180))
        .unwrap();
    w.set_diplomatic_stance(FIRST, SECOND, DiplomaticStance::Ally)
        .unwrap();
    let request = DiplomacyMessage::AttackPlayer(target);
    assert_eq!(
        w.send_diplomacy(FIRST, SECOND, request),
        Err(EconomyError::UnmetRealm)
    );
    w.introduce(FIRST, target);
    assert!(!w.has_met(SECOND, target));
    w.send_diplomacy(FIRST, SECOND, request).unwrap();
    assert_eq!(w.diplomacy_log(SECOND).last().unwrap().message, request);
    assert!(!w.has_met(SECOND, target));
    assert_eq!(
        w.offer_alliance(SECOND, target),
        Err(EconomyError::UnmetRealm)
    );
}
