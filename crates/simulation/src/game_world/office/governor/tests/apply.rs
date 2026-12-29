//! Actions planned together meet the results of earlier purchases and assignments.
use super::*;
use crate::{Age, Stockpile, game_world::economy::BuildTask};
use aoe_core::{Seed, WorldConfig};

const P0: PlayerId = PlayerId(0);

fn province() -> (GameWorld, Plan) {
    let mut w = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    w.initialize_village(P0, TileCoord::new(48, 48)).unwrap();
    let realm = w.economy.players.get_mut(&P0).unwrap();
    realm.age = Age::Castle;
    realm.stockpile = Stockpile {
        food: 10_000,
        wood: 10_000,
        gold: 10_000,
        stone: 10_000,
    };
    let plan = Plan {
        id: OfficeId::governor(P0, 2),
        actions: Vec::new(),
        report: OfficeReport::default(),
        work: 0,
        vacate: false,
        stops: Default::default(),
    };
    (w, plan)
}

#[test]
fn the_second_governor_reports_the_builder_taken_by_the_first() {
    let (mut w, plan) = province();
    let at = TileCoord::new(20, 32);
    let man = w
        .spawn_villager(P0, WorldPosition::from_tile_center(at).unwrap())
        .unwrap();
    let building = w.buildings().next().unwrap().id;
    w.economy.builders.insert(
        man,
        BuildTask {
            building,
            works_repair: false,
            attempts: 0,
            queue: Vec::new(),
        },
    );
    let order = Action::Build(BuildingKind::TownCenter, at, Some(man), true);
    assert_eq!(
        w.apply_governor_action(&plan, P0, order),
        Err((GovernorWork::TownCenter, GovernorStop::NoBuilder))
    );
}
