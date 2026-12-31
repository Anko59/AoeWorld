use super::EventLog;

use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};

use aoe_simulation::{GameWorld, UnitKind};
use flate2::read::GzDecoder;
use std::{fs::File, io::Read, path::Path};

fn rows(path: &Path) -> Vec<Vec<String>> {
    let mut text = String::new();
    GzDecoder::new(File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text.lines()
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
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
    let width = |table: &str| {
        let mut widths = rows(&path).into_iter().filter(|row| row[0] == table);
        widths.next().map(|row| row.len())
    };
    assert_eq!(
        width("units"),
        Some(13),
        "the last column is what it gathers"
    );
    assert_eq!(
        width("realms"),
        Some(20),
        "four more for deliveries by resource"
    );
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
