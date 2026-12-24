use super::{super::HeadlessPlan, HeadlessMatch, order};
use crate::gameplay_match::AppliedOrder;
use aoe_core::PlayerId;
use aoe_protocol::CommandResult;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use std::{fs::File, io::Read, path::Path, time::Duration};

fn rows(path: &Path) -> Vec<Vec<String>> {
    let mut text = String::new();
    GzDecoder::new(File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text.lines()
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

#[tokio::test]
async fn the_log_tells_the_game_and_changes_nothing_in_it() {
    let directory = tempfile::tempdir().unwrap();
    let plan = HeadlessPlan {
        package_directory: directory.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(directory.path(), 128, 3).unwrap(),
        seats: 2,
        seed: 3,
        late_game_percent: None,
        record_orders: false,
        human: false,
    };
    let path = directory.path().join("events.tsv.gz");
    let mut results = Vec::new();
    for logged in [false, true] {
        let game = HeadlessMatch::start(&plan).await.unwrap();
        if logged {
            game.log_events(&path).await.unwrap();
        }
        let played = game.play_to_result(1200, 600, 2, 100_000, Duration::from_secs(5));
        results.push(played.await.unwrap());
        game.finish_events().await.unwrap();
    }
    assert_eq!(results[0], results[1]);

    let rows = rows(&path);
    let of = |table: &str, what: &str| {
        let wanted = |row: &&Vec<String>| row[0] == table && row.iter().any(|cell| cell == what);
        rows.iter().filter(wanted).collect::<Vec<_>>()
    };
    let last = results[1].series.last().unwrap();
    for (player, seat) in last.seats.iter().enumerate() {
        let player = player.to_string();
        let mine = |found: Vec<&Vec<String>>| {
            found.into_iter().filter(|row| row[2] == player).count() as u32
        };
        let villagers = seat.census["Villager"];
        let (first, trained) = (of("events", "start"), of("events", "trained"));
        let kind = |found: Vec<_>| {
            let villager = |row: &&Vec<String>| row[4] == "Villager";
            mine(found.into_iter().filter(villager).collect())
        };
        assert_eq!(kind(first) + kind(trained), villagers);
        let minute: Vec<_> = of("units", "Villager")
            .into_iter()
            .filter(|r| r[1] == "2")
            .collect();
        assert_eq!(mine(minute), villagers);
        assert!(mine(of("orders", "Accepted")) > 0);
        assert!(mine(of("events", "TownCenter")) > 0);
        assert_eq!(mine(of("realms", "Dark")), 3, "minutes 0, 1 and 2");
    }
    for row in &rows {
        let columns = match row[0].as_str() {
            "orders" => 11,
            "events" => 11,
            "units" | "buildings" => 12,
            "realms" => 16,
            "seen" => 8,
            other => panic!("{other}"),
        };
        assert_eq!(row.len(), columns, "{row:?}");
    }
}

#[test]
fn an_order_says_who_where_and_why_not() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("orders.gz");
    let mut out = std::io::BufWriter::new(GzEncoder::new(
        File::create(&path).unwrap(),
        Compression::fast(),
    ));
    let march =
        r#"{"Formation":{"unit_ids":[7,8,9,10,11,12,13,14],"destination":{"x":2048,"y":5000}}}"#;
    let site = r#"{"Build":{"builder_ids":[4],"kind":"Dock","origin":{"x":176,"y":340}}}"#;
    let hit = r#"{"Attack":{"entity_id":715,"target_id":189}}"#;
    for text in [march, site, hit] {
        let order = AppliedOrder {
            tick: 42,
            player: PlayerId(3),
            sequence: 1,
            result: CommandResult::RejectedNotOwner,
            order: text.to_owned(),
        };
        order::write(&mut out, &order).unwrap();
    }
    out.into_inner().unwrap().finish().unwrap();
    let rows = rows(&path);
    let head = |row: &[String]| row[..10].join(" ");
    assert_eq!(
        head(&rows[0]),
        "orders 42 3 Formation RejectedNotOwner 8 7  2 4"
    );
    assert!(rows[0][10].contains("[7,8,9,10,11,12,13,14]"));
    assert_eq!(
        head(&rows[1]),
        "orders 42 3 Build RejectedNotOwner 1 4  176 340"
    );
    assert_eq!(
        head(&rows[2]),
        "orders 42 3 Attack RejectedNotOwner 1 715 189  "
    );
}

#[tokio::test]
async fn a_game_nobody_watches_has_no_person_in_it_and_repeats_exactly() {
    let directory = tempfile::tempdir().unwrap();
    let plan = HeadlessPlan {
        package_directory: directory.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(directory.path(), 128, 3).unwrap(),
        seats: 2,
        seed: 3,
        late_game_percent: None,
        record_orders: false,
        human: false,
    };
    let mut results = Vec::new();
    for unwatched in [false, true, true] {
        let game = HeadlessMatch::start(&plan).await.unwrap();
        if unwatched {
            game.gameplay().play_unwatched().await;
        }
        let played = game.play_to_result(3000, 600, 2, 100_000, Duration::from_secs(5));
        results.push(played.await.unwrap());
    }
    assert_eq!(results[1], results[2]);
    assert_ne!(
        results[0], results[1],
        "the simpler rules play another game"
    );
    let last = results[1].series.last().unwrap();
    assert_eq!(last.seats.len(), 2);
    assert!(last.seats.iter().all(|seat| seat.census["Villager"] > 3));
}
