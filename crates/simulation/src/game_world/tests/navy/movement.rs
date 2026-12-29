use super::*;

#[test]
fn land_armies_cannot_cross_water_without_loading_a_transport() {
    let mut world = coast();
    let (land, water) = bank(&world);
    let soldier = world.spawn_militia(PlayerId(0), at(land)).unwrap();
    assert_eq!(
        world.issue_move(soldier, at(water)),
        Err(GameWorldError::InvalidPosition)
    );
    assert_eq!(world.unit(soldier).unwrap().position, at(land));
}
