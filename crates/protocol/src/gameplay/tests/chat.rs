use super::*;

#[test]
fn chat_wire_preserves_a_private_recipient_and_rejects_invalid_taunts_and_text() {
    let private = MatchChatAudience::Private(PlayerId(2));
    let order = |body| ClientMessage::MatchChatOrder {
        sequence: 12,
        audience: private,
        body,
    };
    for body in [
        MatchChatBody::Text("Meet at the bridge".into()),
        MatchChatBody::Taunt(3),
    ] {
        let message = order(body);
        assert_eq!(
            decode_client(&encode_client(&message).unwrap()).unwrap(),
            message
        );
    }
    for body in [
        MatchChatBody::Text("line\nline".into()),
        MatchChatBody::Taunt(0),
        MatchChatBody::Taunt(255),
    ] {
        let message = order(body);
        assert!(encode_client(&message).is_err());
        assert!(decode_client(&postcard::to_allocvec(&message).unwrap()).is_err());
    }
}

#[test]
fn a_private_chat_frame_cannot_contain_an_unrelated_pair() {
    let view = |viewer| {
        ServerMessage::Diplomacy(DiplomacyView {
            revision: 1,
            viewer,
            chat: vec![MatchChatEntry {
                id: 1,
                from: PlayerId(0),
                audience: MatchChatAudience::Private(PlayerId(1)),
                body: MatchChatBody::Text("Can we make peace?".into()),
            }],
            ..Default::default()
        })
    };
    let valid = view(PlayerId(1));
    assert_eq!(
        decode_server(&encode_server(&valid).unwrap()).unwrap(),
        valid
    );
    let invalid = view(PlayerId(2));
    assert!(encode_server(&invalid).is_err());
    assert!(decode_server(&postcard::to_allocvec(&invalid).unwrap()).is_err());
}
