pub(super) mod crash;
mod entry;
mod generals;
mod ledger;
pub(super) mod watch;

use super::{
    League, Player, Who, controls, deploy, goals, ground,
    instructions::own_costs,
    report::{chance, result},
    scene::{self, Goal, Ground, Opponent, Place},
    trial::{self, Grade, Job, Row},
};
use aoe_core::{Seed, WorldConfig};
use aoe_simulation::{Age, GameWorld, UnitKind};
use std::collections::BTreeSet;

#[test]
fn the_scene_file_reads_and_every_kind_has_one_name() {
    let scenes = scene::all(League::Captains).unwrap();
    let names: BTreeSet<_> = scenes.iter().map(|s| &s.kind).collect();
    assert_eq!(names.len(), scenes.len());
    for s in &scenes {
        assert!(
            s.opponent == Some(Opponent::Nobody) || s.sides.len() >= 2,
            "{}",
            s.kind
        );
        assert!(
            s.sides
                .iter()
                .all(|side| side.orders.iter().all(|o| o.0 < s.seconds))
        );
        assert_eq!(
            s.sides.iter().any(|side| side.ships > 0),
            s.ground == Ground::River
        );
    }
}

#[test]
fn every_mind_meets_todays_and_every_other_from_both_sides() {
    let scenes = scene::all(League::Captains).unwrap();
    let minds = [Who::Today, Who::Idle, Who::Candidate(0), Who::Candidate(1)];
    let duel = scenes.iter().position(|s| s.kind == "open").unwrap();
    let met: Vec<_> = trial::jobs(duel, &scenes[duel], 0, 0, &minds)
        .iter()
        .map(|j| j.minds)
        .collect();
    let [today, idle, a, b] = minds.map(Player::Mind);
    for pair in [[today, idle], [today, a], [today, b], [a, b]] {
        assert!(met.contains(&pair) && met.contains(&[pair[1], pair[0]]));
    }
    assert_eq!(met.len(), 9, "and today's mind once against itself");
    let alone = scenes.iter().position(|s| s.kind == "march").unwrap();
    let jobs = trial::jobs(alone, &scenes[alone], 1, 2, &minds);
    assert_eq!(jobs.len(), 8);
    assert!(
        jobs.iter()
            .all(|j| j.minds[1] == Player::Nobody && j.seed == 5)
    );
}

fn grade(goal: bool, progress: f64) -> Grade {
    Grade {
        goal,
        held: goal.then_some(100),
        progress,
        ..Grade::default()
    }
}

#[test]
fn standing_still_earns_nothing_and_thrift_only_counts_with_the_goal() {
    for goal in [Goal::Hold, Goal::Arrive, Goal::Take] {
        assert_eq!(goals::points(goal, &grade(false, 0.), 600), 0.);
    }
    let whole = goals::points(Goal::Arrive, &grade(true, 1.), 600);
    assert!(whole > 98. && whole <= 100.);
    let mut beaten = grade(false, 0.5);
    beaten.destroyed = 0.5;
    beaten.lost = 0.5;
    assert_eq!(goals::points(Goal::Hold, &beaten, 600), 20.);
}

fn row(field: usize, minds: [Who; 2], points: [f64; 2]) -> Row {
    let job = Job {
        scene: 0,
        field,
        seed: 0,
        minds: minds.map(Player::Mind),
        swapped: false,
    };
    Row {
        job,
        grades: points.map(|points| Grade {
            points,
            ..Grade::default()
        }),
        crashed: [false; 2],
        leaders: [None; 2],
        soldier_ticks: 1,
        milliseconds: 1.,
    }
}

#[test]
fn a_result_sets_a_mind_against_todays_in_the_same_legs() {
    use Who::{Idle, Today};
    let rows = [
        row(0, [Idle, Today], [10., 60.]),
        row(0, [Today, Idle], [70., 20.]),
        row(1, [Idle, Today], [40., 30.]),
        row(1, [Today, Today], [99., 1.]),
    ];
    let rows: Vec<_> = rows.iter().collect();
    let duel = result(&rows, true, Idle);
    assert_eq!((duel.better, duel.worse), (1, 1));
    assert!((duel.points - 70. / 3.).abs() < 1e-9 && (duel.today - 160. / 3.).abs() < 1e-9);
    assert_eq!(result(&rows, true, Today).points, 50.);
}

#[test]
fn ten_fields_of_one_mind_are_no_chance_and_eight_to_two_may_be() {
    assert!(chance(10, 0) < 0.05 / 18.);
    assert!(chance(8, 2) > 0.05);
    assert_eq!(chance(0, 0), 1.);
    assert!((chance(10, 0) - 2. / 1024.).abs() < 1e-12);
    assert!((chance(8, 2) - 112. / 1024.).abs() < 1e-12);
    assert_eq!(chance(540, 540), 1.);
    // The normal approximation with its correction says 0.1221.
    assert!((chance(2_000, 2_100) - 0.1221).abs() < 2e-4);
    assert!(chance(1_500, 2_600) < 1e-9);
}

#[test]
fn what_a_mind_costs_is_told_from_the_rest_of_the_game() {
    // The mind cost 30, 20 of them in a function it calls, and was asked from two places.
    let text = "positions: line\nevents: Ir\nfn=(1) game\n0 100\ncfn=(2) aoe_contest::arena::instructions::mind_thinks_command\ncalls=1 0\n0 25\ncfn=(3) other\ncalls=2 0\n0 900\n\nfn=(2)\n0 10\ncfn=(4) aoe_contest::arena::minds::mind_thinks::own\ncalls=2 0\n0 20\n\nfn=(4)\n0 20\n\nfn=(3)\n0 900\ncfn=(2)\ncalls=1 0\n0 5\n";
    assert_eq!(own_costs(text), (1030, 30));
}

/// Level land and plain soldiers: no nightly game and no catalogue is needed.
#[test]
fn a_scene_of_each_group_plays_the_same_twice_and_doing_nothing_loses() {
    let scenes = scene::all(League::Captains).unwrap();
    for (kind, role) in [
        ("open", 1),
        ("march", 0),
        ("open-town", 0),
        ("reinforced", 1),
    ] {
        let i = scenes.iter().position(|s| s.kind == kind).unwrap();
        let scene = &scenes[i];
        let size = scene.ground.frame().size;
        let realm = ground::Realm {
            civilisation: None,
            age: Age::Castle,
            pool: [UnitKind::Spearman, UnitKind::Archer, UnitKind::Knight].repeat(20),
        };
        let field = ground::Field {
            rect: scene.ground.frame().bounds(),
            realms: [realm.clone(), realm],
            bridge: None,
        };
        let play = |who| {
            let jobs = trial::jobs(i, scene, 0, 0, &[Who::Today, Who::Idle]);
            let job = jobs
                .into_iter()
                .find(|j| j.minds[role] == Player::Mind(who))
                .unwrap();
            let world = GameWorld::new(WorldConfig::new(size.x, size.y, Seed(job.seed)).unwrap());
            trial::play(world.unwrap(), &field, scene, job, None, false).unwrap()
        };
        let idle = play(Who::Idle);
        assert_eq!(idle.grades, play(Who::Idle).grades, "{kind}");
        let today = if scene.duel() {
            idle.grades[0]
        } else {
            play(Who::Today).grades[0]
        };
        let idle = idle.grades[role];
        assert!(
            !idle.goal && idle.points < today.points,
            "{kind}: {idle:?} {today:?}"
        );
    }
}

#[test]
fn an_army_is_drawn_with_every_kind_of_soldier_and_its_rams_go_for_buildings() {
    use UnitKind::*;
    for kind in [Militia, ManAtArms, Archer, Knight, LightCavalry] {
        assert!(ground::fights_on_land(kind), "{kind:?}");
        assert!(!controls::is_siege(kind), "{kind:?}");
    }
    for kind in [Villager, Captain, BatteringRam] {
        assert!(!ground::fights_on_land(kind), "{kind:?}");
    }
    assert!(controls::is_siege(BatteringRam));
}

/// Water or woods in the corner where the player sends one soldier must not stop the contest.
#[test]
fn a_borrowed_soldier_is_sent_where_he_can_walk() {
    let scenes = scene::all(League::Captains).unwrap();
    let i = scenes
        .iter()
        .position(|s| s.kind == "other-orders")
        .unwrap();
    let scene = &scenes[i];
    for job in trial::jobs(i, scene, 0, 0, &[Who::Today, Who::Idle]) {
        let frame = scene.ground.frame();
        let config = WorldConfig::new(frame.size.x, frame.size.y, Seed(job.seed)).unwrap();
        let corners = [0, 1].map(|end| frame.at(Place::Corner, end));
        let land = || {
            let mut world = GameWorld::new(config).unwrap();
            generals::plant(&mut world, |tile| corners.contains(&tile));
            assert!(!world.tile_passable(corners[0]));
            world
        };
        let field = generals::level(scene);
        let mut world = land();
        for army in deploy::armies(&mut world, &field, scene, job, None).unwrap() {
            assert!(world.tile_passable(army.aside), "{:?}", army.aside);
        }
        let row = trial::play(land(), &field, scene, job, None, false);
        assert!(row.is_ok(), "{:?}", row.err());
    }
}

/// Through the example of the guide, as an entered file would.
#[test]
fn a_mind_sets_the_formation_and_stance_of_its_archers() {
    use aoe_core::{CombatStance, Formation, PlayerId};
    let scenes = scene::all(League::Captains).unwrap();
    let i = scenes.iter().position(|s| s.kind == "march").unwrap();
    let scene = &scenes[i];
    let job = trial::jobs(i, scene, 0, 0, &[Who::Today])[0];
    let mut field = generals::level(scene);
    field.realms[0].pool = vec![UnitKind::Archer; 80];
    let size = scene.ground.frame().size;
    let config = WorldConfig::new(size.x, size.y, Seed(job.seed)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    deploy::armies(&mut world, &field, scene, job, None).unwrap();
    world.set_captain_mind(PlayerId(0), std::sync::Arc::new(entry::example::Mind));
    for _ in 0..2 * world.config().tick_hz {
        world.advance();
    }
    let mut archers = 0;
    for u in world.units().filter(|u| u.kind != UnitKind::Captain) {
        assert_eq!(u.stance, CombatStance::StandGround);
        assert_eq!(world.formation(u.id), Some(Formation::Staggered));
        archers += 1;
    }
    assert!(archers > 5);
}
