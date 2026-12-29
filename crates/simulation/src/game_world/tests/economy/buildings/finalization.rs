use super::*;

#[test]
fn an_outpost_has_a_large_line_of_sight_and_costs_wood_and_stone() {
    let (mut world, _, _) = village();
    let worker = villager_beside(&mut world, 100, 100);
    let id = world
        .issue_build(
            PlayerId(0),
            &[worker],
            BuildingKind::Outpost,
            at(100, 100),
            false,
        )
        .unwrap();
    assert_eq!(stock(&world), (200, 175, 100, 195));
    let outpost = world.building(id).unwrap();
    assert_eq!((outpost.los, outpost.max_hp), (40, 500));
    assert_eq!(
        world
            .building(world.buildings().next().unwrap().id)
            .unwrap()
            .los,
        8
    );
    // 15 s = 300 ticks for one builder.
    assert_eq!(finish(&mut world, id, 400), 300);
    assert_eq!(world.building(id).unwrap().hp, 500);
    assert_eq!(
        world.visibility(PlayerId(0), at(140, 100)),
        crate::TileVisibility::Visible
    );
    assert_ne!(
        world.visibility(PlayerId(0), at(141, 100)),
        crate::TileVisibility::Visible
    );
}
