use aoe_sdk::{
    Age, BuildingKind, EntityId, GroundRelic, Order, RelicAction, RelicView, TileCoord, UnitKind,
    WorldPosition,
};

use crate::tests::fake::{FakeWorld, building, unit_of};
use crate::tests::play::{eco, play_fresh, with_age};

fn relic(id: u32, x: i32, y: i32) -> GroundRelic {
    GroundRelic {
        id: EntityId(id),
        position: WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap(),
    }
}

fn church(monks: Vec<crate::view::Unit>, relics: RelicView, gold: u32) -> FakeWorld {
    let mut world = FakeWorld::new(
        monks,
        vec![
            building(1, BuildingKind::TownCenter, (45, 45)),
            building(2, BuildingKind::Monastery, (52, 52)),
        ],
    );
    world.economy = Some(with_age(eco(500, 500, gold, 1, 10), Age::Castle, &[]));
    world.relics = Some(relics);
    world
}

#[test]
fn a_monk_picks_up_the_visible_relic_nearest_to_the_monastery() {
    let monk = unit_of(13, UnitKind::Monk, (50, 50));
    let ground = vec![relic(20, 57, 50), relic(21, 53, 51), relic(22, 210, 230)];
    let world = church(
        vec![monk],
        RelicView {
            ground,
            ..RelicView::default()
        },
        500,
    );
    let (_, orders) = play_fresh(&world);
    assert!(orders.orders.contains(&Order::Relic(RelicAction::PickUp {
        monk: EntityId(13),
        relic: EntityId(21),
    })));
}

#[test]
fn a_relic_carrier_garrisons_in_the_monastery() {
    let monk = unit_of(13, UnitKind::Monk, (50, 50));
    let world = church(
        vec![monk],
        RelicView {
            carriers: vec![EntityId(13)],
            ..RelicView::default()
        },
        500,
    );
    let (_, orders) = play_fresh(&world);
    assert!(orders.orders.contains(&Order::Garrison {
        unit: EntityId(13),
        building: EntityId(2),
    }));
}

#[test]
fn a_monastery_without_a_monk_trains_one() {
    let world = church(Vec::new(), RelicView::default(), 500);
    let (_, orders) = play_fresh(&world);
    assert!(orders.orders.iter().any(|order| matches!(
        order,
        Order::Train {
            building,
            kind: UnitKind::Monk
        } if building.0 == 2
    )));
}

#[test]
fn the_build_order_wants_one_monastery_for_a_nearby_relic_in_castle_age() {
    use crate::tests::fake::with_task;
    use aoe_sdk::{ResourceKind, UnitTask};

    let mut builder = with_task(
        unit_of(13, UnitKind::Villager, (48, 50)),
        UnitTask::Gathering,
    );
    builder.gathering = Some(ResourceKind::Wood);
    builder.carrying = Some((ResourceKind::Wood, 5));
    let mut world = FakeWorld::new(
        vec![builder],
        vec![
            building(1, BuildingKind::TownCenter, (44, 44)),
            building(2, BuildingKind::Barracks, (37, 44)),
            building(3, BuildingKind::ArcheryRange, (40, 39)),
            building(4, BuildingKind::Blacksmith, (49, 39)),
            building(5, BuildingKind::Stable, (43, 52)),
        ],
    );
    let plans_monastery = |world: &FakeWorld| {
        play_fresh(world).1.orders.iter().any(|order| {
            matches!(
                order,
                Order::Build {
                    kind: BuildingKind::Monastery,
                    ..
                }
            )
        })
    };
    world.relics = Some(RelicView {
        ground: vec![relic(20, 60, 53)],
        ..RelicView::default()
    });
    world.economy = Some(with_age(eco(0, 400, 0, 1, 10), Age::Feudal, &[]));
    assert!(!plans_monastery(&world));

    world.economy = Some(with_age(eco(0, 120, 0, 1, 10), Age::Castle, &[]));
    assert!(!plans_monastery(&world));

    world.economy = Some(with_age(eco(0, 400, 0, 1, 10), Age::Castle, &[]));
    assert!(plans_monastery(&world));

    world.relics.as_mut().unwrap().ground = vec![relic(20, 210, 230)];
    assert!(!plans_monastery(&world));
}
