use super::*;

#[test]
fn a_monk_converts_a_knight_before_cheaper_nearby_troops() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let enemy = PlayerId(1);
    let site = TileCoord::new(29, 26);
    let position = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    world
        .insert_building(
            player,
            BuildingKind::Monastery,
            TileRect::from_xywh(29, 26, 3, 3),
            true,
        )
        .unwrap();
    world
        .spawn_kind(player, UnitKind::Monk, position(34, 26))
        .unwrap();
    let militia = world
        .spawn_kind(enemy, UnitKind::Militia, position(35, 26))
        .unwrap();
    let knight = world
        .spawn_kind(enemy, UnitKind::Knight, position(37, 26))
        .unwrap();
    world
        .issue_stance(enemy, &[militia, knight], aoe_core::CombatStance::NoAttack)
        .unwrap();
    world
        .issue_civic_order(player, home, CivicGoal::Convert, site)
        .unwrap();
    for _ in 0..world.config().tick_hz * 2 {
        world.advance();
    }
    assert!(world.unit(knight).is_none());
    let nearby = world.query(TileRect::from_xywh(29, 20, 20, 20)).0;
    assert!(
        nearby
            .iter()
            .any(|unit| unit.kind == UnitKind::Knight && unit.player == player)
    );
    assert_eq!(world.unit(militia).unwrap().player, enemy);
}

#[test]
fn a_general_receives_a_chaplain_from_its_bishop() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let site = TileCoord::new(29, 26);
    let position = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    world
        .insert_building(
            player,
            BuildingKind::Monastery,
            TileRect::from_xywh(29, 26, 3, 3),
            true,
        )
        .unwrap();
    let monk = world
        .spawn_kind(player, UnitKind::Monk, position(28, 26))
        .unwrap();
    let healthy = world
        .spawn_kind(player, UnitKind::General, position(32, 24))
        .unwrap();
    let wounded = world
        .spawn_kind(player, UnitKind::General, position(43, 29))
        .unwrap();
    world.units[world.lookup[&wounded]].state.hp = 5;
    world
        .issue_civic_order(player, home, CivicGoal::Relics, site)
        .unwrap();
    for _ in 0..world.config().tick_hz * 35 {
        world.advance();
    }
    let bishop = world
        .offices()
        .find(|row| row.id.rank == OfficeRank::Bishop)
        .unwrap();
    let request = bishop.chaplain_request(world.tick.0).unwrap();
    let army = world
        .office_held_by(OfficeRank::General, wounded)
        .unwrap()
        .id;
    assert_eq!(request.goal, Goal::ChaplainLoan { army });
    let abbot = world.office_held_by(OfficeRank::Abbot, monk).unwrap();
    assert_eq!(abbot.chaplain_assignment(world.tick.0), Some(army));
    let here = world.unit(monk).unwrap().position.tile_floor();
    assert!(
        distance(here, position(43, 29).tile_floor())
            < distance(here, position(32, 24).tile_floor())
    );
    assert!(world.unit(wounded).unwrap().hp > 5);
    assert_eq!(
        world.unit(healthy).unwrap().hp,
        world.unit(healthy).unwrap().max_hp
    );
}

#[test]
fn an_archbishop_balances_the_work_at_three_monasteries() {
    let (mut world, home) = realm();
    let player = PlayerId(0);
    let first = TileCoord::new(31, 24);
    for x in [first.x, first.x + 8, first.x + 16] {
        world
            .insert_building(
                player,
                BuildingKind::Monastery,
                TileRect::from_xywh(x, first.y, 3, 3),
                true,
            )
            .unwrap();
        world
            .spawn_kind(
                player,
                UnitKind::Monk,
                WorldPosition::from_tile_center(TileCoord::new(x, first.y - 1)).unwrap(),
            )
            .unwrap();
    }
    world
        .issue_civic_order(player, home, CivicGoal::Balance, first)
        .unwrap();
    for _ in 0..4 {
        world.advance();
    }
    let goals: Vec<_> = world
        .offices()
        .filter(|office| office.id.rank == OfficeRank::Abbot)
        .map(|office| {
            (
                office.territory.seat,
                office.intent(world.tick.0).unwrap().goal,
            )
        })
        .collect();
    assert_eq!(
        goals.iter().map(|(_, goal)| *goal).collect::<Vec<_>>(),
        [
            Goal::Civic(CivicGoal::Heal),
            Goal::Civic(CivicGoal::Convert),
            Goal::Civic(CivicGoal::Relics),
        ]
    );
}
