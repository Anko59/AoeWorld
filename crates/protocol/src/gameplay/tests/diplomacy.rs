use super::*;
mod deals;

#[test]
fn diplomacy_messages_pin_the_current_wire() {
    let stance = ClientMessage::DiplomacyOrder {
        sequence: 7,
        player: PlayerId(2),
        stance: DiplomaticStance::Ally,
    };
    let tribute = ClientMessage::TributeOrder {
        sequence: 8,
        player: PlayerId(2),
        market: EntityId(9),
        resource: ResourceKind::Wood,
        amount: 100,
    };
    let flare = ClientMessage::AlliedFlareOrder {
        sequence: 9,
        tile: TileCoord::new(3, 4),
    };
    let victory = ClientMessage::AlliedVictoryOrder {
        sequence: 10,
        enabled: true,
    };
    for (message, bytes) in [
        (stance, vec![49, 7, 2, 2]),
        (tribute, vec![50, 8, 2, 9, 1, 100]),
        (flare, vec![52, 9, 6, 8]),
        (victory, vec![54, 10, 1]),
    ] {
        assert_eq!(encode_client(&message).unwrap(), bytes);
        assert_eq!(decode_client(&bytes).unwrap(), message);
    }

    let view = ServerMessage::Diplomacy(DiplomacyView {
        revision: 7,
        met: vec![PlayerId(2)],
        viewer: PlayerId(0),
        seats: vec![DiplomacySeat {
            player: PlayerId(2),
            name: Some("Lyon".to_owned()),
            stance: DiplomaticStance::Ally,
            offer: AllianceOffer::None,
            truce_seconds: 0,
        }],
        markets: vec![AlliedMarket {
            player: PlayerId(2),
            tile: TileCoord::new(3, 4),
            kind: crate::BuildingKind::Dock,
        }],
        tribute_market: Some(EntityId(9)),
        tribute_fee_permyriad: 0,
        log: vec![DiplomacyEntry {
            id: 1,
            from: PlayerId(2),
            to: PlayerId(0),
            message: DiplomacyMessage::Notice(DiplomacyNotice::AllianceOffered),
        }],
        scoreboard: vec![ScoreboardSeat {
            player: PlayerId(2),
            team: PlayerId(2),
            toward_viewer: DiplomaticStance::Ally,
            surrendered: false,
            points: [5, 15, 30, 60],
        }],
        flares: vec![AlliedFlare {
            player: PlayerId(2),
            tile: TileCoord::new(3, 4),
            expires_at: 37,
        }],
        allied_victory: true,
        crown: Some(aoe_core::CrownState::Seated {
            king: EntityId(10),
            capital: EntityId(6),
        }),
        ..DiplomacyView::default()
    });
    let bytes = [
        15, 7, 0, 1, 2, 1, 4, 76, 121, 111, 110, 2, 0, 0, 1, 2, 6, 8, 9, 1, 9, 0, 1, 1, 2, 0, 6, 1,
        0, 1, 2, 2, 2, 0, 5, 15, 30, 60, 1, 2, 6, 8, 37, 0, 1, 0, 0, 1, 0, 10, 6, 1, 2,
    ];
    assert_eq!(encode_server(&view).unwrap(), bytes);
    assert_eq!(decode_server(&bytes).unwrap(), view);
}

#[test]
fn diplomacy_rejects_non_allied_markets_and_unbounded_names() {
    let seat = DiplomacySeat {
        player: PlayerId(2),
        name: None,
        stance: DiplomaticStance::Neutral,
        offer: AllianceOffer::None,
        truce_seconds: 0,
    };
    let base = DiplomacyView {
        revision: 1,
        seats: vec![seat.clone()],
        ..DiplomacyView::default()
    };
    let misplaced = ServerMessage::Diplomacy(DiplomacyView {
        markets: vec![AlliedMarket {
            player: PlayerId(2),
            tile: TileCoord::new(3, 4),
            kind: crate::BuildingKind::Dock,
        }],
        ..base.clone()
    });
    let long_name = ServerMessage::Diplomacy(DiplomacyView {
        seats: vec![DiplomacySeat {
            name: Some("a".repeat(MAX_DIPLOMACY_NAME + 1)),
            ..seat
        }],
        ..base.clone()
    });
    let enemy_flare = ServerMessage::Diplomacy(DiplomacyView {
        flares: vec![AlliedFlare {
            player: PlayerId(2),
            tile: TileCoord::new(3, 4),
            expires_at: 37,
        }],
        ..base
    });
    for invalid in [misplaced, long_name, enemy_flare] {
        assert!(encode_server(&invalid).is_err());
        assert!(decode_server(&postcard::to_allocvec(&invalid).unwrap()).is_err());
    }
}

#[test]
fn diplomacy_request_pins_the_current_wire_and_rejects_empty_tribute() {
    use aoe_core::DiplomacyMessage;
    let message = ClientMessage::DiplomacyMessageOrder {
        sequence: 12,
        player: PlayerId(2),
        message: DiplomacyMessage::RequestTribute {
            resource: ResourceKind::Gold,
            amount: 100,
        },
    };
    let bytes = [51, 12, 2, 1, 2, 100];
    assert_eq!(encode_client(&message).unwrap(), bytes);
    assert_eq!(decode_client(&bytes).unwrap(), message);
    let invalid = ClientMessage::DiplomacyMessageOrder {
        sequence: 12,
        player: PlayerId(2),
        message: DiplomacyMessage::RequestTribute {
            resource: ResourceKind::Gold,
            amount: 0,
        },
    };
    assert!(encode_client(&invalid).is_err());
    assert!(decode_client(&postcard::to_allocvec(&invalid).unwrap()).is_err());
}

#[test]
fn diplomatic_notices_cannot_forge_a_stance_change() {
    let order = |notice| ClientMessage::DiplomacyMessageOrder {
        sequence: 12,
        player: PlayerId(2),
        message: DiplomacyMessage::Notice(notice),
    };
    let challenge = order(DiplomacyNotice::Challenge);
    assert_eq!(encode_client(&challenge).unwrap(), [51, 12, 2, 6, 0]);
    assert_eq!(decode_client(&[51, 12, 2, 6, 0]).unwrap(), challenge);
    let forged = order(DiplomacyNotice::StanceChanged(DiplomaticStance::Ally));
    assert!(encode_client(&forged).is_err());
    assert!(decode_client(&postcard::to_allocvec(&forged).unwrap()).is_err());
}

#[test]
fn one_human_can_receive_a_same_refresh_burst_from_ninety_nine_rivals() {
    use aoe_core::DiplomacyLog;
    let viewer = PlayerId(0);
    let mut log = DiplomacyLog::default();
    for player in 1_u16..=99 {
        for (index, notice) in [
            DiplomacyNotice::Challenge,
            DiplomacyNotice::AllianceOffered,
            DiplomacyNotice::StanceChanged(DiplomaticStance::Enemy),
        ]
        .into_iter()
        .enumerate()
        {
            log.push(DiplomacyEntry {
                id: u64::from(player - 1) * 3 + index as u64 + 1,
                from: PlayerId(player),
                to: viewer,
                message: DiplomacyMessage::Notice(notice),
            });
        }
    }
    assert_eq!(log.entries().len(), 297);
    let message = ServerMessage::Diplomacy(DiplomacyView {
        revision: 1,
        viewer,
        log: log.entries().to_vec(),
        ..Default::default()
    });
    let wire = encode_server(&message).unwrap();
    assert_eq!(decode_server(&wire).unwrap(), message);
}

#[test]
fn diplomacy_includes_the_last_of_five_hundred_opponents() {
    let order = ClientMessage::DiplomacyOrder {
        sequence: 7,
        player: PlayerId(500),
        stance: DiplomaticStance::Ally,
    };
    let bytes = [49, 7, 244, 3, 2];
    assert_eq!(encode_client(&order).unwrap(), bytes);
    assert_eq!(decode_client(&bytes).unwrap(), order);

    let view = |last: u16| {
        ServerMessage::Diplomacy(DiplomacyView {
            revision: 1,
            viewer: PlayerId(0),
            seats: (0..=last)
                .map(|id| DiplomacySeat {
                    player: PlayerId(id),
                    name: None,
                    stance: DiplomaticStance::Ally,
                    offer: AllianceOffer::None,
                    truce_seconds: 0,
                })
                .collect(),
            ..Default::default()
        })
    };
    let full = view(500);
    assert_eq!(decode_server(&encode_server(&full).unwrap()).unwrap(), full);
    let overflow = view(501);
    assert!(encode_server(&overflow).is_err());
    assert!(decode_server(&postcard::to_allocvec(&overflow).unwrap()).is_err());
}

#[test]
fn conquests_are_server_outcomes_for_exactly_the_two_realms() {
    let event = aoe_core::ConquestEvent {
        attacker: None,
        tick: 100,
        winner: PlayerId(0),
        loser: PlayerId(1),
        kind: aoe_core::ConquestKind::KingKilled,
        entity: EntityId(24),
        at: TileCoord::new(1, 2),
    };
    let message = DiplomacyMessage::Conquest(event);
    assert!(!message.valid_request());
    let frame = |viewer, from| {
        ServerMessage::Diplomacy(DiplomacyView {
            revision: 1,
            viewer,
            log: vec![DiplomacyEntry {
                id: 2,
                from,
                to: event.winner,
                message,
            }],
            ..Default::default()
        })
    };
    for viewer in [event.winner, event.loser] {
        let view = frame(viewer, event.loser);
        assert_eq!(decode_server(&encode_server(&view).unwrap()).unwrap(), view);
    }
    assert!(encode_server(&frame(PlayerId(2), event.loser)).is_err());
    assert!(encode_server(&frame(event.winner, PlayerId(2))).is_err());
}

#[test]
fn a_truce_allows_a_trade_location_without_an_alliance() {
    let player = PlayerId(2);
    let message = ServerMessage::Diplomacy(DiplomacyView {
        revision: 1,
        viewer: PlayerId(0),
        seats: vec![DiplomacySeat {
            player,
            name: None,
            stance: DiplomaticStance::Enemy,
            offer: AllianceOffer::None,
            truce_seconds: 30,
        }],
        markets: vec![AlliedMarket {
            player,
            tile: TileCoord::new(3, 4),
            kind: crate::BuildingKind::Dock,
        }],
        ..DiplomacyView::default()
    });
    let bytes = encode_server(&message).unwrap();
    assert_eq!(decode_server(&bytes).unwrap(), message);
}
