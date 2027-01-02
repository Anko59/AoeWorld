use super::entry::general;
use crate::{
    arena::{
        League, Player, Who, campaign, deploy, goals, ground, scene, site,
        trial::{self, Row},
    },
    entry::check,
};
use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig};
use aoe_simulation::{
    Age, BuildingKind, GameWorld, GeneralMind, STAGE_VERSION, StageBuilding, StageList, UnitKind,
};
use rayon::prelude::*;

#[test]
fn a_mind_for_a_general_names_only_his_module() {
    let source = include_str!("../../generals/example.rs");
    check("example", source, "general").unwrap();
    assert!(check("example", source, "captain").is_err());
    let _: &dyn GeneralMind = &general::Mind;
}

/// Cheap foot soldiers, as most realms of the nightly games have: the largest armies.
pub(super) fn level(scene: &scene::Scene) -> ground::Field {
    let realm = ground::Realm {
        civilisation: None,
        age: Age::Imperial,
        pool: [
            UnitKind::Champion,
            UnitKind::Champion,
            UnitKind::Pikeman,
            UnitKind::Champion,
            UnitKind::LightCavalry,
        ]
        .repeat(16),
    };
    ground::Field {
        rect: scene.ground.frame().bounds(),
        realms: [realm.clone(), realm],
        bridge: None,
    }
}

/// One fight on level land with plain soldiers.
fn play(kind: &str, minds: [Who; 2]) -> Row {
    let (world, field, scene, job) = set_up(kind, minds);
    trial::play(world, &field, &scene, job, None, false).unwrap()
}

fn set_up(kind: &str, minds: [Who; 2]) -> (GameWorld, ground::Field, scene::Scene, trial::Job) {
    let mut scenes = scene::all(League::Generals).unwrap();
    let i = scenes.iter().position(|s| s.kind == kind).unwrap();
    let scene = scenes.swap_remove(i);
    let field = level(&scene);
    let job = trial::jobs(i, &scene, 0, 0, &[Who::Today, Who::Idle])
        .into_iter()
        .find(|job| {
            job.minds[0] == Player::Mind(minds[0])
                && (!scene.duel() || job.minds[1] == Player::Mind(minds[1]))
        })
        .unwrap();
    let size = scene.ground.frame().size;
    let world = GameWorld::new(WorldConfig::new(size.x, size.y, Seed(job.seed)).unwrap());
    (world.unwrap(), field, scene, job)
}

#[test]
fn a_freed_town_that_burned_down_is_not_won() {
    let (mut world, field, scene, job) = set_up("lost-towns", [Who::Today; 2]);
    let mut armies = deploy::armies(&mut world, &field, &scene, job, None).unwrap();
    let towns: Vec<_> = (armies[1..].iter())
        .flat_map(|army| army.towns.iter().map(|town| (army.player, town.0)))
        .collect();
    assert_eq!(towns.len(), 3);
    for (owner, town) in towns {
        armies[0].taken.insert(town);
        world.issue_delete(owner, &[town]).unwrap();
    }
    let (share, won) = goals::look(&world, scene.sides[0].goal, &armies, 0);
    assert!(share == 0. && !won);
}

#[test]
fn a_realm_left_with_a_taken_town_is_still_marched_on() {
    let (mut world, field, scene, job) = set_up("three-realms", [Who::Today; 2]);
    let mut armies = deploy::armies(&mut world, &field, &scene, job, None).unwrap();
    // As if each of the two had lost its town and taken the other's.
    let (head, tail) = armies.split_at_mut(2);
    std::mem::swap(&mut head[1].towns, &mut tail[0].towns);
    let rivals = campaign::rivals(&world, &armies);
    assert!(rivals.iter().all(|rival| rival.town.is_some()));
}

/// A cut whose first army would stand in a closed clearing, or whose ends no way joins. Walls of
/// a realm without a part stand for the trees: both only close their tiles.
#[test]
fn land_with_woods_where_an_army_gathers_is_refused() {
    let scenes = scene::all(League::Generals).unwrap();
    let i = scenes.iter().position(|s| s.kind == "generals").unwrap();
    let scene = &scenes[i];
    let job = trial::jobs(i, scene, 0, 0, &[Who::Today])[0];
    let anchor = scene.ground.frame().at(scene::Place::Home, 0);
    let fate = |wood: &dyn Fn(i32, i32) -> bool| {
        let size = scene.ground.frame().size;
        let config = WorldConfig::new(size.x, size.y, Seed(1)).unwrap();
        let mut world = GameWorld::new(config).unwrap();
        plant(&mut world, |tile| {
            wood(tile.x - anchor.x, tile.y - anchor.y)
        });
        let land = site::land(&world);
        site::stands(world, &land, &level(scene), scene, job, None).map_err(|e| e.to_string())
    };
    assert_eq!(fate(&|_, _| false), Ok(()));
    // All the ground in front of the town, but for two tiles.
    let camp =
        |x: i32, y: i32| (3..40).contains(&x) && y.abs() < 32 && !((14..16).contains(&x) && y == 0);
    let refused = fate(&camp).unwrap_err();
    assert!(refused.contains("no ground for an army"), "{refused}");
    // A belt from edge to edge between the two towns.
    assert_eq!(fate(&|x, _| x == 50).unwrap_err(), "no way to a goal");
}

pub(super) fn plant(world: &mut GameWorld, wood: impl Fn(TileCoord) -> bool) {
    let player = PlayerId(7);
    world.stage_expedition(player, 0);
    let (w, h) = (world.config().width_tiles, world.config().height_tiles);
    let tiles = (0..h).flat_map(|y| (0..w).map(move |x| TileCoord::new(x, y)));
    let buildings: Vec<_> = tiles
        .filter(|&tile| wood(tile))
        .map(|tile| StageBuilding {
            player,
            kind: BuildingKind::StoneWall,
            footprint: TileRect::from_xywh(tile.x, tile.y, 1, 1),
        })
        .collect();
    let asked = buildings.len();
    let laid = world.apply_stage_list(&StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: Vec::new(),
        buildings,
        units: Vec::new(),
        civilisations: None,
    });
    assert_eq!(laid.buildings_placed, asked);
}

/// Both fights of a pair count, for what one side wins by its place the other loses by it.
#[test]
fn doing_nothing_loses_every_kind_that_level_land_can_hold() {
    let scenes = scene::all(League::Generals).unwrap();
    scenes.into_par_iter().for_each(|scene| {
        // No level land has a sea.
        if scene.ground == scene::Ground::Strait {
            return;
        }
        let [today, idle] = if scene.duel() {
            let first = play(&scene.kind, [Who::Today, Who::Idle]).grades;
            let second = play(&scene.kind, [Who::Idle, Who::Today]).grades;
            [[first[0], second[1]], [first[1], second[0]]]
        } else {
            [Who::Today, Who::Idle].map(|who| [play(&scene.kind, [who; 2]).grades[0]; 2])
        };
        let points = |grades: [trial::Grade; 2]| grades[0].points + grades[1].points;
        assert!(idle.iter().all(|g| !g.goal), "{}: {idle:?}", scene.kind);
        assert!(
            points(today) > points(idle),
            "{}: {today:?} {idle:?}",
            scene.kind
        );
    });
}

/// The player repairs what was taken. Else a town burns down once the army has left.
#[test]
fn towns_taken_back_stand_until_the_last_is_free() {
    let row = play("lost-towns", [Who::Today; 2]);
    assert!(row.grades[0].goal, "{:?}", row.grades[0]);
}
