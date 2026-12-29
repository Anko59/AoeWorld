use super::*;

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
