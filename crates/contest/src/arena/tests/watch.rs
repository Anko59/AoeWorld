//! A mind that would hang or end the whole run loses its own games, and nobody else any.
use super::generals::level;
use crate::{
    arena::{Game, League, Player, Who, scene, trial},
    crash::named,
    watch, workers,
    workers::{AHEAD, Workers},
};
use aoe_core::{Seed, WorldConfig};
use aoe_simulation::{
    BuildingKind, CaptainMind, CaptainPlan, CaptainView, GameWorld, GeneralMind, GeneralPlan,
    GeneralView, RecruitView, Stockpile, UnitKind,
};
use serde::{Deserialize, Serialize};
use std::{hint::black_box, process::Command, sync::atomic::Ordering, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Deadly {
    Endless,
    Deep,
    Greedy,
}

fn deep(n: u64) -> u64 {
    let here = black_box([n; 64]);
    if n == u64::MAX {
        0
    } else {
        deep(n + 1) + here[9]
    }
}

impl Deadly {
    /// In its fifth second.
    fn strike(self, tick: u64) {
        if tick < 50 {
            return;
        }
        match self {
            Self::Endless => loop {
                black_box(tick);
            },
            Self::Deep => assert_ne!(deep(tick), 1),
            Self::Greedy => {
                let mut all = vec![tick];
                loop {
                    all.extend(all.clone());
                }
            }
        }
    }
}

impl CaptainMind for Deadly {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        self.strike(view.tick);
        CaptainPlan::default()
    }

    fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
        Vec::new()
    }
}

impl GeneralMind for Deadly {
    fn command(&self, _: &GeneralView) -> GeneralPlan {
        self.strike(u64::MAX / 2);
        GeneralPlan::default()
    }
}

const CHILD: &str = "AOE_CONTEST_TEST_CHILD";

fn play(game: &Game) -> Result<trial::Row, String> {
    let scenes = [League::Captains, League::Generals].map(|league| scene::all(league).unwrap());
    let mut all = scenes.into_iter().flatten();
    let mut scene = all.find(|scene| scene.kind == game.kind).unwrap();
    scene.captain = game.captain;
    let size = scene.ground.frame().size;
    let config = WorldConfig::new(size.x, size.y, Seed(game.job.seed)).unwrap();
    let world = GameWorld::new(config).unwrap();
    named(
        || workers::Game::name(game),
        || trial::play(world, &game.field, &scene, game.job, None, false),
    )
}

/// Not a test: the process that the others start from this same program.
#[test]
fn child() {
    if std::env::var_os(CHILD).is_some() {
        // The name of the test stands on the line so far.
        println!();
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build();
        let pool = pool.unwrap();
        watch::serve(Duration::from_secs(1), |game: Game| {
            pool.install(|| play(&game))
        })
        .unwrap();
    }
}

fn workers(threads: usize) -> Workers<impl Fn() -> Result<Command, crate::BoxError> + Sync> {
    Workers::new(threads, || {
        let mut command = Command::new(std::env::current_exe()?);
        command
            .args(["--exact", "arena::tests::watch::child", "--nocapture"])
            .env(CHILD, "1");
        Ok(command)
    })
}

fn games(league: League, kind: &str, captain: Who, minds: &[Who]) -> Vec<Game> {
    let scenes = scene::all(league).unwrap();
    let i = scenes.iter().position(|s| s.kind == kind).unwrap();
    let jobs = trial::jobs(i, &scenes[i], 0, 0, minds).into_iter();
    jobs.map(|job| Game {
        kind: kind.into(),
        job,
        field: level(&scenes[i]),
        captain,
    })
    .collect()
}

/// A row without the time it took.
fn plain(mut row: trial::Row) -> String {
    row.milliseconds = 0.;
    serde_json::to_string(&row).unwrap()
}

#[test]
fn a_mind_that_never_ends_loses_its_games_and_nobody_else_any() {
    let fatal = [Deadly::Endless, Deadly::Deep, Deadly::Greedy].map(Who::Deadly);
    let minds = [&[Who::Today, Who::Broken], &fatal[..]].concat();
    let games = games(League::Captains, "open", Who::Today, &minds);
    let mut workers = workers(4);
    let rows: Vec<trial::Row> = workers.kind(&games).unwrap();
    assert_eq!(*workers.out(), fatal.into());
    assert_eq!(rows.len(), games.len());
    for (game, row) in games.iter().zip(rows) {
        let lost = game
            .job
            .minds
            .map(|p| fatal.iter().any(|&who| p == Player::Mind(who)));
        if lost == [false; 2] {
            // To the last digit what one process for all would give.
            assert_eq!(plain(row), plain(play(game).unwrap()));
            continue;
        }
        assert_eq!(row.crashed, lost, "{:?}", row.job);
        for (grade, lost) in row.grades.iter().zip(lost) {
            assert!(!lost || !grade.goal && grade.points == 0.);
            assert!(lost || grade.goal && grade.points >= 50.);
        }
    }
}

#[test]
fn a_captain_who_never_ends_falls_silent_under_every_general() {
    let captain = Who::Deadly(Deadly::Deep);
    let games = games(League::Generals, "generals", captain, &[Who::Today]);
    let mut workers = workers(4);
    let rows: Vec<trial::Row> = workers.kind(&games).unwrap();
    assert_eq!(*workers.out(), [captain].into());
    for row in &rows {
        assert_eq!(row.crashed, [false; 2]);
    }
}

/// Every game has two minds that end its process, a serving Captain among them, and there are
/// far more games than may be lost to them. The count is the same with any number of workers, and so is every row.
#[test]
fn two_deadly_minds_in_every_game_end_only_a_few() {
    let captain = Who::Deadly(Deadly::Deep);
    let general = Who::Deadly(Deadly::Greedy);
    let minds = [Who::Today, general];
    let one = games(League::Generals, "generals", captain, &minds);
    let games: Vec<_> = (0..6)
        .flat_map(|seed| {
            one.iter().cloned().map(move |mut game| {
                game.job.seed = seed;
                game
            })
        })
        .collect();
    let run = |threads| {
        let mut workers = workers(threads);
        let rows: Vec<trial::Row> = workers.kind(&games).unwrap();
        assert_eq!(*workers.out(), [captain, general].into());
        let ended = workers.ended.load(Ordering::Relaxed);
        (ended, rows.into_iter().map(plain).collect::<Vec<_>>())
    };
    let (ended, rows) = run(4);
    assert!(games.len() > 2 * AHEAD && ended <= 2 * AHEAD, "{ended}");
    assert!((ended, rows) == run(1));
}

#[test]
fn an_answer_without_measure_is_a_crash() {
    use crate::crash::{Crash, Shield};
    use std::sync::Arc;
    #[derive(Debug)]
    struct Wordy;
    impl CaptainMind for Wordy {
        fn command(&self, _: &CaptainView) -> CaptainPlan {
            CaptainPlan::default()
        }
        fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
            vec![UnitKind::Militia; 1_000_000]
        }
    }
    let crash = Crash::default();
    let build = |_| Arc::new(Wordy) as Arc<dyn CaptainMind>;
    let mind = Shield::new(Who::Today, build, &crash);
    let view = RecruitView {
        civilisation: None,
        building: BuildingKind::Barracks,
        units: Vec::new(),
        engineer: false,
        counts: [0; 5],
        mix: [20; 5],
        ram: UnitKind::BatteringRam,
        stockpile: Stockpile::default(),
    };
    assert!(mind.recruit(&view).is_empty() && crash.happened());
}
