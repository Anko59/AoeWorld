use super::entry::general;
use crate::{
    arena::{
        League, Player, Who, ground, scene,
        trial::{self, Row},
    },
    entry::check,
};
use aoe_core::{Seed, WorldConfig};
use aoe_simulation::{Age, GameWorld, GeneralMind, UnitKind};

#[test]
fn a_mind_for_a_general_names_only_his_module() {
    let source = include_str!("../../generals/example.rs");
    check("example", source, "general").unwrap();
    assert!(check("example", source, "captain").is_err());
    let _: &dyn GeneralMind = &general::Mind;
}

/// One fight on level land with plain soldiers.
fn play(kind: &str, minds: [Who; 2]) -> Row {
    let scenes = scene::all(League::Generals).unwrap();
    let i = scenes.iter().position(|s| s.kind == kind).unwrap();
    let scene = &scenes[i];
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
    let job = trial::jobs(i, scene, 0, 0, &[Who::Today, Who::Idle])
        .into_iter()
        .find(|job| job.minds == minds.map(Player::Mind))
        .unwrap();
    let size = scene.ground.frame().size;
    let world = GameWorld::new(WorldConfig::new(size.x, size.y, Seed(job.seed)).unwrap());
    trial::play(world.unwrap(), &field, scene, job, None, false).unwrap()
}

#[test]
fn a_general_who_does_nothing_loses_to_todays() {
    for minds in [[Who::Today, Who::Idle], [Who::Idle, Who::Today]] {
        let row = play("generals", minds);
        let [a, b] = row.grades;
        let (today, idle) = if minds[0] == Who::Today {
            (a, b)
        } else {
            (b, a)
        };
        assert_eq!(row.grades, play("generals", minds).grades);
        assert!(today.goal && !idle.goal && idle.points < today.points);
    }
}
