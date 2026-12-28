use super::*;

fn terms() -> DealTerms {
    DealTerms {
        give: DealClauses {
            domains: vec![EntityId(9)],
            provinces: vec![EntityId(10)],
            resources: [2, 3, 4, 5],
        },
        want: DealClauses {
            domains: vec![EntityId(11)],
            provinces: vec![],
            resources: [0, 0, 25, 0],
        },
        truce_seconds: 300,
        stance: Some(DiplomaticStance::Neutral),
    }
}

fn order(action: DealAction) -> ClientMessage {
    ClientMessage::DealOrder {
        sequence: 3,
        player: PlayerId(1),
        action,
    }
}

#[test]
fn the_two_sides_and_every_answer_pin_the_wire() {
    use DealAction::*;
    for (action, bytes) in [
        (
            Offer(terms()),
            vec![
                67, 3, 1, 0, 1, 9, 1, 10, 2, 3, 4, 5, 1, 11, 0, 0, 0, 25, 0, 172, 2, 1, 1,
            ],
        ),
        (Accept { offer: 7 }, vec![67, 3, 1, 1, 7]),
        (Refuse { offer: 7 }, vec![67, 3, 1, 2, 7]),
        (Withdraw { offer: 7 }, vec![67, 3, 1, 3, 7]),
        (Seats, vec![67, 3, 1, 4]),
    ] {
        let message = order(action);
        assert_eq!(encode_client(&message).unwrap(), bytes);
        assert_eq!(decode_client(&bytes).unwrap(), message);
    }
}

#[test]
fn refuse_an_empty_overlapping_oversized_or_contradictory_deal() {
    let bad = |action| {
        let message = order(action);
        assert!(encode_client(&message).is_err());
        assert!(decode_client(&postcard::to_allocvec(&message).unwrap()).is_err());
    };
    bad(DealAction::Accept { offer: 0 });
    bad(DealAction::Offer(DealTerms::default()));
    let mut invalid = terms();
    invalid.want.domains.push(EntityId(9));
    bad(DealAction::Offer(invalid));
    let mut invalid = terms();
    invalid.give.domains = (50..115).map(EntityId).collect();
    bad(DealAction::Offer(invalid));
    let mut invalid = terms();
    invalid.want.provinces = (50..67).map(EntityId).collect();
    bad(DealAction::Offer(invalid));
    bad(DealAction::Offer(DealTerms {
        truce_seconds: 86401,
        ..terms()
    }));
    bad(DealAction::Offer(DealTerms {
        stance: Some(DiplomaticStance::Enemy),
        ..terms()
    }));
}

#[test]
fn only_parties_receive_one_offer_per_pair_and_clients_cannot_report_success() {
    let offered = OpenDeal {
        id: 2,
        from: PlayerId(0),
        to: PlayerId(1),
        terms: terms(),
        seconds_left: 45,
        domain_counts: [3, 1],
    };
    let view = |viewer, offers| {
        ServerMessage::Diplomacy(DiplomacyView {
            revision: 1,
            viewer: PlayerId(viewer),
            offers,
            seats_listed: Some(ListedSeats {
                player: PlayerId(0),
                seats: vec![DealSeat {
                    id: EntityId(9),
                    tile: TileCoord::new(4, 5),
                    governor: Some(EntityId(10)),
                    from_capital: Some(14),
                    people: None,
                }],
            }),
            ..Default::default()
        })
    };
    for counts in [[1, 1], [3, 0], [3, 2]] {
        let mut bad = offered.clone();
        bad.domain_counts = counts;
        assert!(encode_server(&view(1, vec![bad])).is_err());
    }
    let good = view(1, vec![offered.clone()]);
    assert_eq!(decode_server(&encode_server(&good).unwrap()).unwrap(), good);
    assert!(encode_server(&view(2, vec![offered.clone()])).is_err());
    assert!(encode_server(&view(0, vec![offered.clone(), offered])).is_err());
    let fake = ClientMessage::DiplomacyMessageOrder {
        sequence: 1,
        player: PlayerId(1),
        message: DiplomacyMessage::Notice(DiplomacyNotice::Deal {
            offer: 2,
            outcome: DealOutcome::Accepted,
        }),
    };
    assert!(encode_client(&fake).is_err());
}
