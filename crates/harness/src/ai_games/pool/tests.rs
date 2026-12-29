use super::*;

#[test]
fn the_card_must_be_active_local_and_within_the_two_classes() {
    let mut bot = Bot {
        id: "tiny".into(),
        name: "Tiny".into(),
        family: "tiny".into(),
        level: "light".into(),
        rating: 1500.0,
        error: 10.0,
        hz: 2.0,
    };
    let card =
        json!({"id":"tiny","kind":"open","author":{"by":""},"state":"active","decision_hz":2});
    assert!(eligible(&card, &bot).is_ok());
    for (field, value) in [
        ("kind", json!("guest")),
        ("author", json!({"by":"guest"})),
        ("state", json!("dropped")),
        ("decision_hz", json!(3)),
    ] {
        let mut bad = card.clone();
        bad[field] = value;
        assert!(eligible(&bad, &bot).is_err());
    }
    bot.level = "heavy".into();
    assert!(eligible(&card, &bot).is_err());
}
