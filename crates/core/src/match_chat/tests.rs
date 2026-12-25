use super::*;

#[test]
fn a_whole_number_or_slash_number_activates_a_de_taunt() {
    assert_eq!(
        MatchChatBody::parse("3", false),
        Some(MatchChatBody::Taunt(3))
    );
    assert_eq!(
        MatchChatBody::parse("/3", true),
        Some(MatchChatBody::Taunt(3))
    );
    assert_eq!(
        MatchChatBody::parse("3", true),
        Some(MatchChatBody::Text("3".into()))
    );
    assert_eq!(
        MatchChatBody::parse("104", false),
        Some(MatchChatBody::Taunt(104))
    );
    for input in ["I need 3", "106", "/999", "-3", "+3"] {
        assert_eq!(
            MatchChatBody::parse(input, false),
            Some(MatchChatBody::Text(input.into()))
        );
    }
}

#[test]
fn chat_text_has_one_bounded_line_of_utf8() {
    assert_eq!(
        MatchChatBody::parse("  שלום 地図  ", false),
        Some(MatchChatBody::Text("שלום 地図".into()))
    );
    for input in ["  ", "line\nline", "escape\u{1b}", "\u{0000}"] {
        assert_eq!(MatchChatBody::parse(input, false), None);
    }
    let long = "é".repeat(MAX_MATCH_CHAT_TEXT_BYTES);
    assert_eq!(MatchChatBody::parse(&long, false), None);
}
