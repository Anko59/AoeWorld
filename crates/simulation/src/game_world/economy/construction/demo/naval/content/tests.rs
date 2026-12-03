use super::*;
#[test]
fn coastal_castle_trains_a_trebuchet_that_stays_packed_until_ordered() {
    let (package, elevation, water) =
        GameWorld::naval_battle_environment(aoe_scenario::SMOKE.seed).unwrap();
    let mut world = GameWorld::from_prepared_map(package, elevation, water, Vec::new(), Vec::new())
        .unwrap()
        .without_loose_rocks();
    world.prepare_content_roster(0, false).unwrap();
    let castle = world
        .player_buildings(SEATS[0])
        .find(|building| building.kind == BuildingKind::Castle)
        .unwrap()
        .id;
    world
        .issue_train(SEATS[0], castle, UnitKind::Trebuchet)
        .unwrap();
    for _ in 0..120 {
        world.advance();
    }
    let treb = world.units().find(|unit| unit.kind.is_trebuchet()).unwrap();
    assert_eq!(treb.kind, UnitKind::Trebuchet);
    let id = treb.id;
    let target = world.player_buildings(SEATS[1]).next().unwrap().id;
    world.issue_attack(SEATS[0], id, target).unwrap();
    for _ in 0..120 {
        world.advance();
    }
    assert_eq!(world.unit(id).unwrap().kind, UnitKind::TrebuchetUnpacked);
}
