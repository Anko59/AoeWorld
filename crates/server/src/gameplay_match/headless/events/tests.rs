use super::{super::HeadlessPlan, EventLog, HeadlessMatch, order};
use crate::gameplay_match::AppliedOrder;
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};
use aoe_protocol::CommandResult;
use aoe_simulation::{GameWorld, UnitKind};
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
    let gather = r#"{"Each":[{"Gather":{"entity_id":5,"resource_id":90}},{"Gather":{"entity_id":6,"resource_id":90}}]}"#;
    let patrol = r#"{"PatrolSelection":[[7,8,9],{"x":2048,"y":5000}]}"#;
    let stop = r#"{"StopSelection":[7,8,9]}"#;
    let trade = r#"{"Trade":[7,9]}"#;
    let land = r#"{"Unload":{"transport_id":12,"destination":{"x":176,"y":340}}}"#;
    let bell = r#"{"TownBell":3}"#;
    for text in [march, site, hit, gather, patrol, stop, trade, land, bell] {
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
    let short: Vec<_> = rows[3..]
        .iter()
        .map(|r| format!("{} {}", r[3], r[5..10].join(" ")))
        .collect();
    let told = [
        "Gather 2 5 90  ",
        "PatrolSelection 3 7  2 4",
        "StopSelection 3 7   ",
        "Trade 1 7 9  ",
        "Unload 1 12  176 340",
        "TownBell 1  3  ",
    ];
    assert_eq!(short, told);
}

#[test]
fn slow_siege_is_named_and_a_conquered_realm_is_told_what_was_taken() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("siege.gz");
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let (own, foe) = (PlayerId(0), PlayerId(1));
    let home = TileCoord::new(80, 80);
    world
        .place_town_center(own, TileCoord::new(20, 20))
        .unwrap();
    let center = world.place_town_center(foe, home).unwrap();
    world.set_diplomacy_ai_seats(&[own, foe]);
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let siege = world
        .spawn_kind(own, UnitKind::Trebuchet, at(70, 82))
        .unwrap();
    let villager = world.spawn_villager(foe, at(100, 100)).unwrap();
    world.issue_attack(own, siege, center).unwrap();
    let mut log = EventLog::create(&path, vec![own, foe]).unwrap();
    log.observe(&world, Vec::new()).unwrap();
    while world.surrendered_to(foe).is_none() {
        assert!(world.tick().0 < 6000, "the Town Center still stands");
        world.advance();
        log.observe(&world, Vec::new()).unwrap();
    }
    for _ in 0..20 {
        world.advance();
        log.observe(&world, Vec::new()).unwrap();
    }
    log.out.into_inner().unwrap().finish().unwrap();
    let told: Vec<_> = rows(&path)
        .into_iter()
        .filter(|row| row[0] == "events" && row[3] != "start")
        .map(|row| [&row[2..6], &row[8..]].concat().join(" "))
        .collect();
    let has = |line: String| assert!(told.contains(&line), "{line}: {told:?}");
    has(format!(
        "1 seat_captured TownCenter {} 0 {} TrebuchetUnpacked",
        center.0, siege.0
    ));
    has(format!(
        "1 kingdom_taken TownCenter {} 0 {} TrebuchetUnpacked",
        center.0, siege.0
    ));
    has(format!("0 captured TownCenter {} 1  ", center.0));
    has(format!("1 taken TownCenter {} 0  ", center.0));
    has(format!("0 converted Villager {} 1  ", villager.0));
    has(format!("1 taken Villager {} 0  ", villager.0));
    let meetings = rows(&path)
        .into_iter()
        .filter(|row| row[0] == "events" && row[3] == "met")
        .map(|row| (row[2].clone(), row[8].clone()))
        .collect::<Vec<_>>();
    assert_eq!(
        meetings,
        [
            ("0".to_owned(), "1".to_owned()),
            ("1".to_owned(), "0".to_owned())
        ]
    );
    let seen = |row: &Vec<String>| row[0] == "seen" && row[2] == "0" && row[4] == "TownCenter";
    assert!(
        rows(&path).iter().any(seen),
        "the siege sees what it captures"
    );
}

#[test]
fn a_unit_won_over_by_a_monk_is_converted_not_trained() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("monk.gz");
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let (own, foe) = (PlayerId(0), PlayerId(1));
    for (player, corner) in [(own, 20), (foe, 100)] {
        let site = TileCoord::new(corner, corner);
        world.place_town_center(player, site).unwrap();
    }
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let monk = world.spawn_kind(own, UnitKind::Monk, at(60, 60)).unwrap();
    let villager = world.spawn_villager(foe, at(64, 60)).unwrap();
    world.issue_attack(own, monk, villager).unwrap();
    let mut log = EventLog::create(&path, vec![own, foe]).unwrap();
    log.observe(&world, Vec::new()).unwrap();
    while world.unit(villager).is_some() {
        assert!(world.tick().0 < 2000, "the Monk convinces nobody");
        world.advance();
        log.observe(&world, Vec::new()).unwrap();
    }
    for _ in 0..20 {
        world.advance();
        log.observe(&world, Vec::new()).unwrap();
    }
    log.out.into_inner().unwrap().finish().unwrap();
    let told: Vec<_> = rows(&path)
        .into_iter()
        .filter(|row| row[0] == "events" && row[4] == "Villager" && row[3] != "start")
        .map(|row| [&row[2..4], &row[8..9]].concat().join(" "))
        .collect();
    assert_eq!(told, ["0 converted 1", "1 taken 0"]);
}
