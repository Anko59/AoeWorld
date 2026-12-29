use super::moments::{Cast, Game};
use super::play::{self, Job, Run};
use super::report::{compare, rows, table};
use super::scenarios::{ARMIES, CLASSES, Figure, Kind, SCENARIOS, Size, TOWNS};
use aoe_core::{EntityId, Formation, PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};
use aoe_simulation::{GameWorld, Terrain, UnitKind};
use std::path::Path;

mod places;

const LOST: Figure = Figure {
    id: "lost",
    label: "Men lost",
    unit: "men",
    main: true,
};

fn run(moment: usize, watched: bool, lost: f64) -> Run {
    Run {
        moment,
        watched,
        figures: [("lost".to_owned(), lost)].into(),
        ..Run::default()
    }
}

/// Two moments with 100 and 200 lost: that difference is the moments', not chance.
fn pairs(gap: f64) -> Vec<(Run, Run)> {
    [(0, 99.0), (0, 101.0), (1, 199.0), (1, 201.0)]
        .map(|(moment, lost)| (run(moment, true, lost), run(moment, false, lost + gap)))
        .into()
}

#[test]
fn a_gap_is_judged_against_runs_of_the_same_moment() {
    let judge = |gap: f64| {
        let pairs = pairs(gap);
        let pairs: Vec<_> = pairs.iter().map(|(a, b)| (a, b)).collect();
        compare(&LOST, &pairs).unwrap()
    };
    let far = judge(-15.0);
    assert_eq!(far.gap_percent, Some(-10.0));
    // Runs of one moment lie 1 from their mean: a deviation of the square root of 2.
    assert!((far.watched.spread.unwrap() - 2_f64.sqrt()).abs() < 1e-9);
    assert_eq!(far.real, Some(true));
    assert_eq!(judge(1.5).real, Some(false));
}

#[test]
fn one_run_a_moment_says_nothing_about_chance() {
    let pairs = [(run(0, true, 5.0), run(0, false, 9.0))];
    let pairs: Vec<_> = pairs.iter().map(|(a, b)| (a, b)).collect();
    let found = compare(&LOST, &pairs).unwrap();
    assert_eq!((found.watched.spread, found.real), (None, None));
}

#[test]
fn a_figure_one_run_lacks_is_compared_over_the_others() {
    let mut pairs = pairs(0.0);
    pairs[0].1.figures.clear();
    let left: Vec<_> = pairs.iter().map(|(a, b)| (a, b)).collect();
    assert_eq!(
        compare(&LOST, &left).unwrap().watched.mean,
        (101.0 + 199.0 + 201.0) / 3.0
    );
    for (_, unwatched) in &mut pairs {
        unwatched.figures.clear();
    }
    let none: Vec<_> = pairs.iter().map(|(a, b)| (a, b)).collect();
    assert!(compare(&LOST, &none).is_none());
}

/// What is written on the way holds no moment of which a run is still to come.
#[test]
fn half_a_moment_is_not_written() {
    let runs = [
        run(0, false, 1.0),
        run(1, false, 2.0),
        run(1, true, 3.0),
        run(2, true, 4.0),
    ];
    assert_eq!(super::finished(&runs, 2), runs[1..3]);
    assert!(super::finished(&runs[..2], 2).is_empty());
}

#[test]
fn every_id_is_its_own() {
    let own = |ids: Vec<&str>| {
        let mut one = ids.clone();
        one.sort_unstable();
        one.dedup();
        assert_eq!(one.len(), ids.len(), "{ids:?}");
    };
    own(SCENARIOS.iter().map(|scenario| scenario.id).collect());
    for scenario in SCENARIOS {
        own(scenario.figures.iter().map(|figure| figure.id).collect());
    }
    let battle = SCENARIOS.iter().find(|s| s.id == "f1-300").unwrap();
    for class in CLASSES {
        let id = format!("lost_small_{class}");
        assert!(battle.figures.iter().any(|figure| figure.id == id), "{id}");
    }
}

/// Every count of villagers and of men belongs to one size, and each size to what it is called.
#[test]
fn sizes_neither_overlap_nor_leave_a_gap() {
    for sizes in [&TOWNS[..], &ARMIES[..]] {
        for pair in sizes.windows(2) {
            assert_eq!(pair[0].to + 1, pair[1].from);
        }
        for size in sizes {
            assert_eq!(size.off(size.about), Some(0.0));
            let ends = [size.from - 1, size.from, size.to, size.to + 1];
            let inside = ends.map(|count| size.off(count).is_some());
            assert_eq!(inside, [false, true, true, false]);
        }
    }
}

#[test]
fn a_scenario_is_asked_for_by_its_id_or_its_group() {
    let asked = |wanted: &str| {
        let named = SCENARIOS.iter().filter(|s| s.is(wanted));
        named.map(|s| s.id).collect::<Vec<_>>()
    };
    assert_eq!(asked("f1-100"), ["f1-100"]);
    assert_eq!(asked("e1"), ["e1-20", "e1-60", "e1-200"]);
    assert_eq!(asked("").len(), SCENARIOS.len());
}

#[test]
fn a_glance_looks_every_other_minute() {
    let looks = |id: &str, watched| {
        let job = Job {
            scenario: SCENARIOS.iter().position(|s| s.id == id).unwrap(),
            moment: 0,
            nudge: 0,
            watched,
        };
        [0, 59, 60, 119, 120].map(|second| job.looks(second))
    };
    assert_eq!(looks("t1-town", false), [true, true, false, false, true]);
    assert_eq!(looks("t1-town", true), [true; 5]);
    assert_eq!(looks("e1-60", false), [false; 5]);
}

/// Open ground of 384 by 384 tiles with nobody on it: no water or wood stops an army.
fn plain() -> GameWorld {
    GameWorld::new(WorldConfig::new(384, 384, Seed(7)).unwrap()).unwrap()
}

/// No map package: `plain` has none.
const NO_MAP: [u8; 32] = [0; 32];

/// A made-up map of 384 tiles, bare, and its hash.
fn map(directory: &Path) -> (GameWorld, String) {
    let hash = aoe_server::HeadlessMatch::store_square_package(directory, 384, 3).unwrap();
    (play::bare(directory, &hash, None).unwrap(), hash)
}

fn centre(tile: TileCoord) -> WorldPosition {
    WorldPosition::from_tile_center(tile).unwrap()
}

/// The middle of the most open ground of 80 by 32 tiles.
fn field(world: &GameWorld) -> TileCoord {
    let Terrain::Map { generator, .. } = world.terrain() else {
        panic!("a map");
    };
    let open = |x, y| {
        let tile = generator.tile_and_node_with_cancel(TileCoord::new(x, y), &|| false);
        matches!(tile, Ok(Some((tile, None))) if tile.passable)
    };
    let (_, x, y) = (0..18)
        .flat_map(|row| (0..12).map(move |column| (24 * column + 8, 18 * row + 8)))
        .map(|(x, y)| {
            let tiles = (y..y + 32)
                .step_by(2)
                .flat_map(|y| (x..x + 80).step_by(2).map(move |x| (x, y)));
            (tiles.filter(|&(x, y)| open(x, y)).count(), x, y)
        })
        .max()
        .unwrap();
    TileCoord::new(x + 40, y + 16)
}

/// `count` men of `player` around `at`.
fn stand(world: &mut GameWorld, player: PlayerId, at: TileCoord, count: usize) -> Vec<EntityId> {
    let kinds = [UnitKind::ManAtArms, UnitKind::Archer, UnitKind::Knight];
    let mut men = Vec::new();
    for (x, y) in (-10..10).flat_map(|y| (-8..8).map(move |x| (x, y))) {
        if men.len() < count {
            let kind = kinds[men.len() % kinds.len()];
            let at = centre(TileCoord::new(at.x + x, at.y + y));
            men.extend(world.spawn_kind(player, kind, at));
        }
    }
    assert_eq!(men.len(), count);
    men
}

fn game(world: &GameWorld, content: [u8; 32]) -> Game {
    Game {
        cut: None,
        late: false,
        name: "made up".to_owned(),
        minute: 0,
        map: blake3::Hash::from_bytes(content).to_hex().to_string(),
        people: Vec::new(),
        world: world.snapshot(content).unwrap(),
        public: true,
    }
}

/// A battle found in a game and cut out: the watched run is fought by every man, the unwatched one
/// is held as a battle, a nudge changes what happens, and a run repeats to the last number.
#[test]
fn a_battle_is_found_cut_out_and_played_both_ways() {
    let (mut world, at) = (plain(), TileCoord::new(216, 216));
    let realms = [PlayerId(0), PlayerId(1)];
    let camps = [-12, 12].map(|x| TileCoord::new(at.x + x, at.y));
    for side in [0, 1] {
        let men = stand(&mut world, realms[side], camps[side], 100 - 10 * side);
        let to = centre(camps[1 - side]);
        let line = Formation::Line;
        world
            .issue_formation_move(realms[side], &men, line, to, false, true)
            .unwrap();
    }
    let small = Kind::Battle(ARMIES[0]);
    // They stand together, but nobody strikes yet.
    assert!(game(&world, NO_MAP).moments(small, 5, 1).is_empty());
    let fighting = |world: &GameWorld| world.units().filter(|u| u.attack_target.is_some()).count();
    for _ in 0..200 {
        if fighting(&world) < 20 {
            world.advance();
        }
    }
    assert!(fighting(&world) >= 20);
    let game = game(&world, NO_MAP);
    let large = Kind::Battle(ARMIES[1]);
    assert!(game.moments(large, 5, 1).is_empty());
    let found = game.moments(small, 5, 1);
    assert_eq!(found.len(), 1);
    let Cast::Battle([large, small]) = &found[0].cast else {
        panic!("{:?}", found[0].cast);
    };
    assert_eq!((large.len(), small.len()), (100, 90));
    let scenario = SCENARIOS.iter().position(|s| s.id == "f1-100").unwrap();
    let fight = |watched, nudge| {
        let job = Job {
            scenario,
            moment: 0,
            nudge,
            watched,
        };
        let mut run = play::play(plain(), &found[0], job).unwrap();
        (run.cpu_ns, run.instructions) = (0, None);
        run
    };
    let (watched, unwatched) = (fight(true, 0), fight(false, 0));
    assert_eq!((watched.shortcuts, watched.units), (0, 190));
    assert!(unwatched.shortcuts > 0, "{:?}", unwatched.figures);
    assert!(watched.figures["lost_large"] + watched.figures["lost_small"] > 50.0);
    assert_eq!(fight(false, 0), unwatched);
    assert_ne!(fight(true, 1).figures, watched.figures);
    let mut moments: Vec<_> = SCENARIOS.iter().map(|_| Vec::new()).collect();
    moments[scenario] = found.clone();
    let rows = rows(&[watched, unwatched], &moments);
    assert_eq!(rows.len(), 1);
    assert!(table(&rows).contains("| **The larger army wins** (won) |"));
    let written = serde_json::to_value(&rows[0]).unwrap();
    assert_eq!(written["id"], "f1-100");
    assert_eq!(written["ends"]["size"], serde_json::json!([144, 144]));
    assert_eq!(
        written["ends"]["ground"].as_str().unwrap(),
        "g".repeat(24 * 24)
    );
    // Nothing of a person's own save says where it was.
    moments[scenario][0].public = false;
    let again = [fight(true, 0), fight(false, 0)];
    let private = serde_json::to_value(&super::report::rows(&again, &moments)[0]).unwrap();
    assert!(private.get("ends").is_none());
}

#[test]
fn a_march_is_found_by_where_its_men_are_sent() {
    // The men stand on the corner where four squares of 48 tiles meet.
    let (mut world, at) = (plain(), TileCoord::new(48, 200));
    let men = stand(&mut world, PlayerId(0), at, 80);
    let goal = centre(TileCoord::new(at.x + 150, at.y));
    let line = Formation::Line;
    world
        .issue_formation_move(PlayerId(0), &men, line, goal, false, false)
        .unwrap();
    let game = game(&world, NO_MAP);
    let found = game.moments(Kind::March(ARMIES[0]), 5, 1);
    assert_eq!(found.len(), 1, "{:?}", game.world.formations);
    let Cast::March(sent) = &found[0].cast else {
        panic!("{:?}", found[0].cast);
    };
    // Nobody is missed who stands across the border of a square.
    assert_eq!(sent.len(), 80);
    assert!(sent.iter().all(|&(id, to)| men.contains(&id) && to == goal));
    assert!(found[0].place.contains(at) && found[0].place.contains(goal.tile_floor()));
    assert_eq!(found[0].start.units.len(), 80);
}
