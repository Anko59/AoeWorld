//! Actions planned together meet the results of earlier purchases and assignments.
use super::*;
use crate::{Age, Stockpile, game_world::economy::BuildTask};
use aoe_core::{ResourceKind, Seed, WorldConfig};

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

#[test]
fn an_earlier_appointment_leaves_the_vassal_short_beside_a_waiting_town() {
    let (mut w, mut plan) = province();
    plan.stop(GovernorWork::TownCenter, GovernorStop::NoBuilder);
    let gold = |kind| w.player_unit_training(P0, kind).unwrap().cost.gold;
    let steward = gold(UnitKind::Steward);
    let vassal = gold(UnitKind::Vassal);
    let site = w.building_cost(P0, BuildingKind::TownCenter).gold;
    let action = Action::Train(EntityId(17), UnitKind::Vassal, false);
    w.economy.players.get_mut(&P0).unwrap().stockpile.gold = site + steward + vassal;
    assert_eq!(w.governor_can_pay(P0, &action, &plan.stops), Ok(()));
    w.economy.players.get_mut(&P0).unwrap().stockpile.gold -= steward;
    assert_eq!(
        w.governor_can_pay(P0, &action, &plan.stops),
        Err((GovernorWork::Vassal, GovernorStop::Kept(ResourceKind::Gold)))
    );
}
