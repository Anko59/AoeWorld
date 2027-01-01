use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig, WorldPosition};
use aoe_protocol::UnitTask;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn worker_activity_ignores_stale_moving_and_gathering_tasks_without_orders() {
    use aoe_simulation::UnitTask as SimTask;
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let villager = world.spawn_villager(PlayerId(0), at(30, 30)).unwrap();
    for task in [SimTask::Moving, SimTask::Gathering, SimTask::Carrying] {
        let unit = aoe_simulation::GameUnit {
            task,
            ..world.unit(villager).unwrap()
        };
        assert_eq!(unit_state(&world, &unit).task, UnitTask::Idle);
    }
    world.issue_move(villager, at(40, 30)).unwrap();
    world.advance();
    assert_eq!(
        unit_state(&world, &world.unit(villager).unwrap()).task,
        UnitTask::Moving
    );
}

#[test]
fn seat_research_round_trips_in_its_actual_queue_and_completion_age() {
    use aoe_protocol::{GameplayServerMessage, decode_gameplay_server, encode_gameplay_server};
    use aoe_simulation::civilisations::{CivilisationPack, TreeKind, imported::Slots};
    let mut pack: CivilisationPack = serde_json::from_str(include_str!(
        "../../../../simulation/src/civilisations/default.json"
    ))
    .unwrap();
    let civ = &mut pack.civilisations[0];
    let node = civ
        .tree
        .iter_mut()
        .find(|node| node.kind == TreeKind::Tech && node.id == 15)
        .unwrap();
    node.age = Some(1);
    node.building = Some(109);
    let guilds = civ.research.get_mut(&15).unwrap();
    guilds.locations[0].building = 109;
    guilds.locations[0].seconds = 0;
    guilds.locations[0].button = 1;
    guilds.cost = Default::default();
    guilds.cost.food = 1;
    let owner = PlayerId(0);
    let mut world = GameWorld::new(Default::default()).unwrap();
    world
        .set_civilisation_rules(owner, civ.compiled(&Slots::default()).unwrap())
        .unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let center = world
        .buildings()
        .find(|b| b.kind == aoe_simulation::BuildingKind::TownCenter)
        .unwrap()
        .id;
    world
        .issue_research(owner, center, aoe_simulation::Tech::Guilds)
        .unwrap();
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut world = GameWorld::new(world.config()).unwrap();
    world
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    for finished in [false, true] {
        if finished {
            for _ in 0..=world.config().tick_hz {
                world.advance();
            }
        }
        let state = player(&world, owner).unwrap();
        let building = wire_building_state(&world.building(center).unwrap(), Some(owner));
        assert_eq!(building.production_queue.is_empty(), finished);
        assert_eq!(state.age, Age::Dark);
        assert_eq!(state.researched & Tech::Guilds.bit() != 0, finished);
        let message = GameplayServerMessage::Tick {
            revision: 2,
            tick: world.tick(),
            changed_units: vec![],
            removals: vec![],
            changed_players: vec![state],
            changed_buildings: vec![building],
            building_removals: vec![],
        };
        let bytes = encode_gameplay_server(&message).unwrap();
        assert_eq!(decode_gameplay_server(&bytes).unwrap(), message);
    }
}

#[test]
fn blocked_research_on_wire_tracks_combined_choices_and_cancellation() {
    use aoe_protocol::{GameplayServerMessage, decode_gameplay_server, encode_gameplay_server};
    use aoe_simulation::{
        Tech as T,
        civilisations::{CivilisationPack, TreeKind, bindings, imported::Slots},
    };
    let mut pack: CivilisationPack = serde_json::from_str(include_str!(
        "../../../../simulation/src/civilisations/default.json"
    ))
    .unwrap();
    let civ = &mut pack.civilisations[0];
    let hp = (0, 4, -1, 0, 90.);
    let speed = (0, 4, -1, 5, 1.5);
    for (tech, commands) in [
        (T::Loom, vec![hp, speed]),
        (T::TownWatch, vec![hp]),
        (T::DoubleBitAxe, vec![speed]),
    ] {
        let id = bindings::TECHS.iter().find(|r| r.0 == tech).unwrap().1;
        let node = civ
            .tree
            .iter_mut()
            .find(|n| n.id == id && n.kind == TreeKind::Tech)
            .unwrap();
        node.age = Some(1);
        node.building = Some(109);
        let row = civ.research.get_mut(&id).unwrap();
        row.commands = commands;
        row.locations[0].building = 109;
        row.locations[0].seconds = 1;
        row.cost = Default::default();
        row.cost.food = 1;
        row.prerequisites.clear();
        row.required_count = 0;
    }
    let owner = PlayerId(0);
    let mut world = GameWorld::new(Default::default()).unwrap();
    world
        .set_civilisation_rules(owner, civ.compiled(&Slots::default()).unwrap())
        .unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let center = world
        .buildings()
        .find(|b| b.kind == aoe_simulation::BuildingKind::TownCenter)
        .unwrap()
        .id;
    let check = |w: &GameWorld, blocked| {
        let message = GameplayServerMessage::Tick {
            revision: 2,
            tick: w.tick(),
            changed_units: vec![],
            removals: vec![],
            changed_players: vec![player(w, owner).unwrap()],
            changed_buildings: vec![],
            building_removals: vec![],
        };
        let bytes = encode_gameplay_server(&message).unwrap();
        let GameplayServerMessage::Tick {
            changed_players, ..
        } = decode_gameplay_server(&bytes).unwrap()
        else {
            panic!()
        };
        assert_eq!(
            changed_players[0].blocked_research & Tech::Loom.bit() != 0,
            blocked
        );
    };
    world.issue_research(owner, center, T::TownWatch).unwrap();
    for _ in 0..=world.config().tick_hz {
        world.advance();
    }
    check(&world, false);
    world
        .issue_research(owner, center, T::DoubleBitAxe)
        .unwrap();
    check(&world, true);
    assert!(world.issue_research(owner, center, T::Loom).is_err());
    let job = world.building(center).unwrap().production_queue[0];
    world
        .issue_cancel_production(owner, center, job.id, false)
        .unwrap();
    check(&world, false);
    world.issue_research(owner, center, T::Loom).unwrap();
}
