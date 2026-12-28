use super::*;
use serde_json::json;

#[test]
fn the_draw_keeps_the_maintained_players_leaders_and_fresh_entries_but_no_guests() {
    let mut cards = BTreeMap::new();
    let mut ranking = Vec::new();
    for i in 0..28 {
        let id = format!("candidate{i}");
        let mut card = json!({"state":"active","kind":"scratch","author":{"by":""},"decision_hz":2.0,"large_games":28-i});
        match i {
            0 => card["author"]["by"] = json!("visitor"),
            1 => card["kind"] = json!("guest"),
            2 => card["state"] = json!("failed"),
            _ => {}
        }
        ranking.push(json!({"id":id}));
        cards.insert(id, card);
    }
    let entries = select(&cards, &ranking, "kit", "game");
    assert_eq!(entries.len(), LEVELS.len() + 20);
    assert_eq!(entries[0].id, "reference");
    assert!(entries[..LEVELS.len()].iter().all(|e| e.version == "game"));
    let leaders = &entries[LEVELS.len()..][..10];
    assert!(
        leaders
            .iter()
            .all(|e| e.version == "kit" && e.source == "leader")
    );
    assert_eq!(leaders[0].id, "candidate3");
    assert_eq!(leaders[9].id, "candidate12");
    let new = &entries[LEVELS.len() + 10..];
    assert_eq!(new[0].id, "candidate27");
    assert_eq!(new[9].id, "candidate18");
}

#[test]
fn one_failed_build_costs_only_its_seats_and_keeps_the_first_forfeit_tick() {
    let mut broken = aoe_server::SeatReport::default();
    let mut good = aoe_server::SeatReport::default();
    assert_eq!(executable(None, &mut broken, 30), "/usr/bin/false");
    assert_eq!(
        executable(Some(&"player".to_owned()), &mut good, 30),
        "player"
    );
    assert!(good.forfeit.is_none());
    executable(None, &mut broken, 90);
    assert_eq!(broken.forfeit.unwrap().0, 30);
}
