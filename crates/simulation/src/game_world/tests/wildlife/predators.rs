use super::*;

#[test]
fn villagers_close_to_melee_wolves_instead_of_shooting() {
    let mut w = world();
    let villager = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let wolf = w.spawn_animal(AnimalKind::Wolf, at(104, 100)).unwrap();
    w.issue_hunt(PlayerId(0), &[villager], wolf).unwrap();
    w.advance();
    assert_eq!(w.animal(wolf).unwrap().hp, AnimalKind::Wolf.rules().hp);
    assert_ne!(w.unit(villager).unwrap().task, UnitTask::Hunting);
    run(&mut w, 120);
    assert!(w.animal(wolf).unwrap().hp < AnimalKind::Wolf.rules().hp);
    let hits = w.combat_telemetry().melee_hits;
    assert!(hits > 0);
    assert_eq!(w.owner_load(PlayerId(0)).hits_taken, hits);
}

#[test]
fn animals_cannot_spawn_in_an_enclosed_tree_clearing() {
    let mut w = world();
    for (x, y) in [
        (99, 99),
        (100, 99),
        (101, 99),
        (99, 100),
        (101, 100),
        (99, 101),
        (100, 101),
        (101, 101),
    ] {
        w.insert_building(
            PlayerId(0),
            BuildingKind::PalisadeWall,
            aoe_core::TileRect::from_xywh(x, y, 1, 1),
            true,
        )
        .unwrap();
    }
    assert!(w.spawn_animal(AnimalKind::Wolf, at(100, 100)).is_err());
}
