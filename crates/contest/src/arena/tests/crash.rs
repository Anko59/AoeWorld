//! Who pays for a panic: a mind its game, the game the run.
use super::generals::level;
use crate::{
    arena::{
        League, Player, Who, report, scene,
        trial::{self, Row},
    },
    crash::named,
};
use aoe_core::{Seed, WorldConfig};
use aoe_simulation::{
    CaptainMind, CaptainPlan, CaptainView, GameWorld, GeneralMind, GeneralPlan, GeneralView,
    RecruitView, UnitKind,
};

/// Counts past the end of a number in its tenth second.
#[derive(Debug)]
pub(in crate::arena) struct Broken;

fn overflow(ticks: u64) {
    let second = u8::try_from(ticks / 10).unwrap_or(u8::MAX);
    assert!(second + (u8::MAX - 9) > 0);
}

impl CaptainMind for Broken {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        overflow(view.tick);
        CaptainPlan::default()
    }

    fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
        Vec::new()
    }
}

impl GeneralMind for Broken {
    fn command(&self, view: &GeneralView) -> GeneralPlan {
        let far = view.captains.len() + 1;
        let _ = view.captains[far].position;
        GeneralPlan::default()
    }
}

fn games(league: League, kind: &str) -> (Vec<scene::Scene>, Vec<Row>) {
    let scenes = scene::all(league).unwrap();
    let i = scenes.iter().position(|s| s.kind == kind).unwrap();
    let scene = &scenes[i];
    let rows = trial::jobs(i, scene, 0, 0, &[Who::Today, Who::Broken])
        .into_iter()
        .filter(|job| job.minds.contains(&Player::Mind(Who::Broken)))
        .map(|job| {
            let size = scene.ground.frame().size;
            let config = WorldConfig::new(size.x, size.y, Seed(job.seed)).unwrap();
            let world = GameWorld::new(config).unwrap();
            trial::play(world, &level(scene), scene, job, None, false).unwrap()
        })
        .collect();
    (scenes, rows)
}

#[test]
fn a_mind_that_panics_loses_its_game_and_the_run_goes_on() {
    for (league, kind) in [
        (League::Captains, "open"),
        (League::Captains, "march"),
        (League::Generals, "generals"),
    ] {
        let (scenes, rows) = games(league, kind);
        assert_eq!(rows.len(), 2);
        for row in &rows {
            let broken = row.job.minds.map(|m| m == Player::Mind(Who::Broken));
            assert_eq!(row.crashed, broken, "{kind}");
            for (grade, _) in row.grades.iter().zip(broken).filter(|(_, b)| *b) {
                assert!(!grade.goal && grade.held.is_none() && grade.points == 0.);
            }
            // Nobody had met yet. Who is left alone has won all the same.
            if kind != "march" {
                let left = row.grades.iter().zip(broken).find(|(_, b)| !b).unwrap().0;
                assert!(left.goal && left.points >= 50., "{kind}: {left:?}");
                // At the tick of the crash: a mind is asked before its game has run a second.
                assert!(left.held.is_some_and(|tick| tick > 0), "{kind}: {left:?}");
            }
            // The game ended there.
            assert!(
                row.soldier_ticks > 0 && row.soldier_ticks < 60_000,
                "{row:?}"
            );
        }
        let contest = report::contest(&scenes, &rows, &[Who::Today, Who::Broken], None);
        let value = serde_json::to_value(&contest).unwrap();
        assert_eq!(value["minds"][0]["crashes"], 0);
        assert_eq!(value["minds"][1]["crashes"], 2);
    }
}

#[test]
fn a_panic_of_the_game_ends_the_run_and_names_the_game() {
    let job = || "open field 5".to_owned();
    let failed = named(job, || -> Result<(), String> { panic!("no unit {}", 7) });
    assert_eq!(
        failed.unwrap_err(),
        "open field 5: the game panicked: no unit 7"
    );
    let failed = named(job, || -> Result<(), String> { Err("no ground".into()) });
    assert_eq!(failed.unwrap_err(), "open field 5: no ground");
    assert_eq!(named(job, || Ok::<_, String>(3)), Ok(3));
}
