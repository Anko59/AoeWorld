//! An army with Engineers crosses rivers on one order of its General (#1642).
use super::*;
use aoe_core::Crossing;

const ME: PlayerId = PlayerId(0);

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// Six Militia and their General west of the water, and `engineers` beside them.
fn army(mut world: GameWorld, engineers: usize) -> (GameWorld, EntityId, Vec<EntityId>) {
    world.place_town_center(ME, TileCoord::new(6, 10)).unwrap();
    let player = world.economy.players.get_mut(&ME).unwrap();
    player.age = crate::Age::Castle;
    player.stockpile = Stockpile {
        food: 2_000,
        wood: 2_000,
        stone: 2_000,
        ..Default::default()
    };
    clear_nodes(&mut world, TileRect::from_xywh(12, 8, 50, 26));
    fixture::survey(&mut world, ME, TileCoord::new(36, 20), 28);
    let soldiers = (0..6)
        .map(|n| {
            world
                .spawn_kind(ME, UnitKind::Militia, at(20 + n % 2, 18 + n / 2))
                .unwrap()
        })
        .collect();
    for n in 0..engineers {
        world
            .spawn_kind(ME, UnitKind::Engineer, at(18, 16 + n as i32))
            .unwrap();
    }
    let general = world.spawn_kind(ME, UnitKind::General, at(18, 14)).unwrap();
    world.prepare_navigation(&|| false).unwrap();
    (world, general, soldiers)
}

fn march(world: &mut GameWorld, general: EntityId, to: WorldPosition) {
    world
        .issue_player_formation_move(ME, &[general], aoe_core::Formation::Line, to, false, false)
        .unwrap();
}

fn crossing(world: &GameWorld, general: EntityId) -> Option<Crossing> {
    world.general_status(general).unwrap().crossing
}

fn across(world: &GameWorld, ids: &[EntityId], x: i32) -> usize {
    ids.iter()
        .filter(|&&id| world.unit(id).unwrap().position.tile_floor().x >= x)
        .count()
}

fn bridges(world: &GameWorld) -> usize {
    world
        .buildings()
        .filter(|b| b.kind == BuildingKind::Bridge && b.is_complete())
        .count()
}

/// Advances until `done`, at most `seconds` of game time.
fn until(world: &mut GameWorld, seconds: usize, done: impl Fn(&GameWorld) -> bool) -> bool {
    for _ in 0..seconds {
        if done(world) {
            return true;
        }
        advance(world, 20);
    }
    done(world)
}

#[test]
fn one_order_takes_an_army_with_an_engineer_over_the_river() {
    let (mut world, general, soldiers) = army(river_width(true, 30..34), 1);
    march(&mut world, general, at(48, 20));
    assert!(
        until(&mut world, 60, |w| crossing(w, general)
            == Some(Crossing::Laying)),
        "the Engineer starts a bridge: {:?}",
        world.general_status(general)
    );
    assert!(
        until(&mut world, 180, |w| across(w, &soldiers, 40) == 6),
        "every soldier crosses: {:?}",
        world.general_status(general)
    );
    assert_eq!(bridges(&world), 1);
    assert!(
        world
            .buildings()
            .any(|b| b.bridge_span.is_some_and(|s| s.wooden))
    );
    assert_eq!(world.counters()["army_bridges"], 1);
    assert_eq!(crossing(&world, general), None);
}

#[test]
fn two_rivers_take_two_bridges_and_still_one_order() {
    let world = rivers_sized(true, &[28..31, 38..41], 100, None, 3_840);
    let (mut world, general, soldiers) = army(world, 2);
    march(&mut world, general, at(52, 20));
    assert!(
        until(&mut world, 400, |w| across(w, &soldiers, 44) == 6),
        "every soldier crosses: {:?}",
        world.general_status(general)
    );
    assert_eq!(bridges(&world), 2);
}

#[test]
fn a_general_says_why_his_army_stops_at_the_river() {
    let (mut world, general, soldiers) = army(river_width(true, 30..34), 0);
    march(&mut world, general, at(48, 20));
    assert!(until(&mut world, 90, |w| crossing(w, general)
        == Some(Crossing::NoEngineer)));
    assert_eq!(bridges(&world), 0);
    assert_eq!(across(&world, &soldiers, 30), 0);

    let (mut world, general, soldiers) = army(river_width(true, 30..34), 1);
    world.economy.players.get_mut(&ME).unwrap().stockpile.stone = 0;
    march(&mut world, general, at(48, 20));
    assert!(until(&mut world, 90, |w| crossing(w, general)
        == Some(Crossing::NoMaterials)));
    world.economy.players.get_mut(&ME).unwrap().stockpile.stone = 500;
    assert!(
        until(&mut world, 180, |w| across(w, &soldiers, 40) == 6),
        "the army goes on once the stone is there: {:?}",
        world.general_status(general)
    );
}

#[test]
fn a_bridge_left_half_built_is_finished_not_begun_anew() {
    let (mut world, general, soldiers) = army(river_width(true, 30..34), 1);
    march(&mut world, general, at(48, 20));
    assert!(until(&mut world, 60, |w| w
        .buildings()
        .any(|b| b.kind == BuildingKind::Bridge)));
    advance(&mut world, 20 * 3);
    assert_eq!(bridges(&world), 0);
    let engineer = world
        .units()
        .find(|u| u.kind == UnitKind::Engineer)
        .unwrap()
        .id;
    world.issue_stop(ME, engineer).unwrap();
    assert!(
        until(&mut world, 240, |w| across(w, &soldiers, 40) == 6),
        "{:?}",
        world.general_status(general)
    );
    let begun = world.buildings().filter(|b| b.kind == BuildingKind::Bridge);
    assert_eq!(begun.count(), 1);
}

#[test]
fn enemies_at_the_bank_keep_the_engineers_back() {
    let (mut world, general, _) = army(river_width(true, 30..34), 1);
    for y in [16, 20, 24] {
        world
            .spawn_kind(PlayerId(1), UnitKind::Militia, at(36, y))
            .unwrap();
    }
    world.set_fog_disabled(true);
    march(&mut world, general, at(48, 20));
    assert!(
        until(&mut world, 90, |w| crossing(w, general)
            == Some(Crossing::Enemies)),
        "{:?}",
        world.general_status(general)
    );
    assert_eq!(bridges(&world), 0);
}

#[test]
fn engineers_join_a_general_on_the_march_and_ten_are_enough() {
    let (mut world, general, _) = army(river_width(true, 30..34), 0);
    let crew: Vec<_> = (0..12)
        .map(|n| {
            world
                .spawn_kind(ME, UnitKind::Engineer, at(14 + n % 3, 20 + n / 3))
                .unwrap()
        })
        .collect();
    let led = |w: &GameWorld| {
        crew.iter()
            .filter(|&&id| w.general_controller(id) == Some(general))
            .count()
    };
    // One its owner sent somewhere keeps to himself until ordered together.
    world.issue_move(crew[0], at(13, 26)).unwrap();
    world.general_player_order(ME, &[crew[0]], None);
    advance(&mut world, 20 * 20);
    assert_eq!(led(&world), 0);
    march(&mut world, general, at(24, 20));
    assert_eq!(led(&world), 10);
    assert_eq!(world.general_controller(crew[0]), None);
    let squads = world.general_status(general).unwrap().squads;
    let engineers: Vec<_> = squads
        .iter()
        .flatten()
        .filter(|s| s.kind == crate::SquadKind::Engineers)
        .map(|s| s.size)
        .collect();
    assert_eq!(engineers, [10]);
    assert_eq!(
        world.general_status(general).unwrap().counts,
        [6, 0, 0, 0, 0],
        "they fill no fighting role"
    );

    let (mut world, general, _) = army(river_width(true, 30..34), 0);
    let lone = world
        .spawn_kind(ME, UnitKind::Engineer, at(14, 20))
        .unwrap();
    world.issue_move(lone, at(13, 26)).unwrap();
    world.general_player_order(ME, &[lone], None);
    world
        .issue_player_formation_move(
            ME,
            &[lone, general],
            aoe_core::Formation::Line,
            at(24, 20),
            false,
            false,
        )
        .unwrap();
    assert_eq!(world.general_controller(lone), Some(general));
}

#[test]
fn a_saved_army_still_waits_for_its_bridge() {
    let (mut world, general, soldiers) = army(river_width(true, 30..34), 1);
    world.economy.players.get_mut(&ME).unwrap().stockpile.stone = 0;
    march(&mut world, general, at(48, 20));
    assert!(until(&mut world, 90, |w| crossing(w, general)
        == Some(Crossing::NoMaterials)));
    let (mut restored, _) =
        crate::game_world::tests::snapshot_roundtrip::roundtrip(&world, river_width(true, 30..34));
    assert_eq!(crossing(&restored, general), Some(Crossing::NoMaterials));
    restored
        .economy
        .players
        .get_mut(&ME)
        .unwrap()
        .stockpile
        .stone = 500;
    assert!(
        until(&mut restored, 240, |w| across(w, &soldiers, 40) == 6),
        "{:?}",
        restored.general_status(general)
    );
}

fn engineers(world: &GameWorld) -> Vec<EntityId> {
    world
        .units()
        .filter(|u| u.kind == UnitKind::Engineer)
        .map(|u| u.id)
        .collect()
}

#[test]
fn a_new_order_ends_the_wait_for_the_bridge_of_the_old_one() {
    let (mut world, general, _) = army(river_width(true, 30..34), 1);
    march(&mut world, general, at(48, 20));
    assert!(until(&mut world, 60, |w| crossing(w, general)
        == Some(Crossing::Laying)));
    let here = world.unit(general).unwrap().position.tile_floor();
    march(&mut world, general, at(here.x - 1, here.y));
    world
        .issue_player_formation_move(
            ME,
            &[general],
            aoe_core::Formation::Line,
            at(here.x - 2, here.y + 2),
            true,
            false,
        )
        .unwrap();
    // The old bridge never gets done, so only the new order can end the wait.
    for _ in 0..60 {
        let site = world
            .buildings()
            .find(|b| b.kind == BuildingKind::Bridge)
            .unwrap()
            .id;
        advance(&mut world, 10);
        world.wake_construction(site);
        world.economy.buildings.get_mut(&site).unwrap().work_done = 0;
        assert_ne!(crossing(&world, general), Some(Crossing::Laying));
    }
    assert_eq!(bridges(&world), 0);
    assert_eq!(
        world.economy.generals.armies[&general].owner_march, None,
        "both legs are walked"
    );
}

#[test]
fn an_engineer_at_work_elsewhere_keeps_his_job_and_the_other_bridges() {
    let (mut world, general, soldiers) = army(river_width(true, 30..34), 2);
    let busy = engineers(&world)[0];
    let castle = world
        .issue_build(
            ME,
            &[busy],
            BuildingKind::Castle,
            TileCoord::new(14, 26),
            false,
        )
        .unwrap();
    march(&mut world, general, at(48, 20));
    assert!(until(&mut world, 60, |w| crossing(w, general)
        == Some(Crossing::Laying)));
    assert_eq!(world.economy.builders[&busy].building, castle);
    assert!(until(&mut world, 180, |w| across(w, &soldiers, 40) == 6));

    // Alone and busy he is not free for the river.
    let (mut world, general, _) = army(river_width(true, 30..34), 1);
    let busy = engineers(&world)[0];
    let castle = world
        .issue_build(
            ME,
            &[busy],
            BuildingKind::Castle,
            TileCoord::new(14, 26),
            false,
        )
        .unwrap();
    march(&mut world, general, at(48, 20));
    assert!(until(&mut world, 90, |w| crossing(w, general)
        == Some(Crossing::NoEngineer)));
    assert_eq!(world.economy.builders[&busy].building, castle);
}

#[test]
fn an_army_of_ten_squads_still_takes_its_engineers() {
    let (mut world, general, _) = army(river_width(true, 30..34), 0);
    // Six Militia are one squad; nine of five fill the ten.
    for n in 0..45 {
        let ram = world
            .spawn_kind(ME, UnitKind::BatteringRam, at(14 + n % 9, 23 + n / 9))
            .unwrap();
        let ram = world.unit(ram).unwrap();
        world.claim_general_unit(general, ram);
    }
    let sizes = |w: &GameWorld, kind| -> Vec<_> {
        let squads = w.general_status(general).unwrap().squads;
        let of_kind = squads.iter().flatten().filter(|s| s.kind == kind);
        of_kind.map(|s| s.size).collect()
    };
    assert_eq!(sizes(&world, crate::SquadKind::Siege), [5; 9]);
    for n in 0..2 {
        world
            .spawn_kind(ME, UnitKind::Engineer, at(18 + n, 13))
            .unwrap();
    }
    march(&mut world, general, at(24, 20));
    assert_eq!(sizes(&world, crate::SquadKind::Engineers), [2]);
    let ram = world
        .spawn_kind(ME, UnitKind::BatteringRam, at(14, 30))
        .unwrap();
    let ram = world.unit(ram).unwrap();
    world.claim_general_unit(general, ram);
    assert_eq!(sizes(&world, crate::SquadKind::Siege), [5; 9]);
}

#[test]
fn an_army_of_two_hundred_soldiers_takes_ten_engineers_on_top() {
    let (mut world, general, _) = army(river_width(true, 30..34), 0);
    let mut claim = |kind, count: i32| {
        for n in 0..count {
            let id = world
                .spawn_kind(ME, kind, at(12 + n % 17, 9 + n / 17))
                .unwrap();
            let unit = world.unit(id).unwrap();
            world.claim_general_unit(general, unit);
        }
        world.economy.generals.armies[&general].members.len()
    };
    assert_eq!(claim(UnitKind::Militia, 201), 200);
    assert_eq!(claim(UnitKind::Engineer, 11), 210);
    // Stop and General only reach every one of them.
    march(&mut world, general, at(24, 20));
    world.stop_general(general);
    let members = &world.economy.generals.armies[&general].members;
    assert!(members.iter().all(|&id| world.movement_order(id).is_none()));
}

#[test]
fn only_armed_imported_units_guard_a_bank() {
    use crate::civilisation::{CivilisationRules, ImportedUnit};
    for (attack, expected) in [(0, Crossing::Laying), (6, Crossing::Enemies)] {
        let (mut world, general, _) = army(river_width(true, 30..34), 1);
        let kind = UnitKind::from_imported_land(0).unwrap();
        let mut combat = *crate::unit_combat(UnitKind::Archer);
        combat.kind = kind;
        combat.attack = attack;
        let mut rules = CivilisationRules::new(7);
        rules.add_imported_unit(ImportedUnit {
            native_id: 3000,
            name: "Stranger".into(),
            age: crate::Age::Castle,
            combat,
            training_sites: vec![],
            required: None,
            counted_prerequisites: None,
            projectile: None,
            windup_millis: None,
            range_hundredths: [0, 100],
            death_millis: None,
            stat_effects: vec![],
            unit_class: 6,
        });
        world.set_civilisation_rules(PlayerId(1), rules).unwrap();
        for y in [16, 20, 24] {
            world.spawn_kind(PlayerId(1), kind, at(36, y)).unwrap();
        }
        world.set_fog_disabled(true);
        march(&mut world, general, at(48, 20));
        assert!(
            until(&mut world, 90, |w| crossing(w, general).is_some()),
            "{:?}",
            world.general_status(general)
        );
        assert_eq!(crossing(&world, general), Some(expected), "attack {attack}");
    }
}

#[test]
fn a_tower_at_the_bank_keeps_the_engineers_back() {
    let (mut world, general, _) = army(river_width(true, 30..34), 1);
    for y in [14, 20, 26] {
        world
            .insert_building(
                PlayerId(1),
                BuildingKind::WatchTower,
                TileRect::from_xywh(36, y, 1, 1),
                true,
            )
            .unwrap();
    }
    world.set_fog_disabled(true);
    march(&mut world, general, at(48, 20));
    assert!(
        until(&mut world, 90, |w| crossing(w, general)
            == Some(Crossing::Enemies)),
        "{:?}",
        world.general_status(general)
    );
    assert_eq!(bridges(&world), 0);
}

#[path = "army/survey.rs"]
mod survey;
