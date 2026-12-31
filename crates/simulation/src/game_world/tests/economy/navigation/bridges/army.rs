//! An army with Engineers crosses rivers on one order of its Captain (#1642).
use super::*;
use aoe_core::Crossing;

const ME: PlayerId = PlayerId(0);

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// Six Militia and their Captain west of the water, and `engineers` beside them.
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
    let captain = world.spawn_kind(ME, UnitKind::Captain, at(18, 14)).unwrap();
    world.prepare_navigation(&|| false).unwrap();
    (world, captain, soldiers)
}

fn march(world: &mut GameWorld, captain: EntityId, to: WorldPosition) {
    world
        .issue_player_formation_move(ME, &[captain], aoe_core::Formation::Line, to, false, false)
        .unwrap();
}

fn crossing(world: &GameWorld, captain: EntityId) -> Option<Crossing> {
    world.captain_status(captain).unwrap().crossing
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
    let (mut world, captain, soldiers) = army(river_width(true, 30..34), 1);
    march(&mut world, captain, at(48, 20));
    assert!(
        until(&mut world, 60, |w| crossing(w, captain)
            == Some(Crossing::Laying)),
        "the Engineer starts a bridge: {:?}",
        world.captain_status(captain)
    );
    assert!(
        until(&mut world, 180, |w| across(w, &soldiers, 40) == 6),
        "every soldier crosses: {:?}",
        world.captain_status(captain)
    );
    assert_eq!(bridges(&world), 1);
    assert!(
        world
            .buildings()
            .any(|b| b.bridge_span.is_some_and(|s| s.wooden))
    );
    assert_eq!(world.counters()["army_bridges"], 1);
    assert_eq!(crossing(&world, captain), None);
}

#[test]
fn two_rivers_take_two_bridges_and_still_one_order() {
    let world = rivers_sized(true, &[28..31, 38..41], 100, None, 3_840);
    let (mut world, captain, soldiers) = army(world, 2);
    march(&mut world, captain, at(52, 20));
    assert!(
        until(&mut world, 400, |w| across(w, &soldiers, 44) == 6),
        "every soldier crosses: {:?}",
        world.captain_status(captain)
    );
    assert_eq!(bridges(&world), 2);
}

#[test]
fn a_captain_says_why_his_army_stops_at_the_river() {
    let (mut world, captain, soldiers) = army(river_width(true, 30..34), 0);
    march(&mut world, captain, at(48, 20));
    assert!(until(&mut world, 90, |w| crossing(w, captain)
        == Some(Crossing::NoEngineer)));
    assert_eq!(bridges(&world), 0);
    assert_eq!(across(&world, &soldiers, 30), 0);

    let (mut world, captain, soldiers) = army(river_width(true, 30..34), 1);
    world.economy.players.get_mut(&ME).unwrap().stockpile.stone = 0;
    march(&mut world, captain, at(48, 20));
    assert!(until(&mut world, 90, |w| crossing(w, captain)
        == Some(Crossing::NoMaterials)));
    world.economy.players.get_mut(&ME).unwrap().stockpile.stone = 500;
    assert!(
        until(&mut world, 180, |w| across(w, &soldiers, 40) == 6),
        "the army goes on once the stone is there: {:?}",
        world.captain_status(captain)
    );
}

#[test]
fn a_bridge_left_half_built_is_finished_not_begun_anew() {
    let (mut world, captain, soldiers) = army(river_width(true, 30..34), 1);
    march(&mut world, captain, at(48, 20));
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
        world.captain_status(captain)
    );
    let begun = world.buildings().filter(|b| b.kind == BuildingKind::Bridge);
    assert_eq!(begun.count(), 1);
}

#[test]
fn enemies_at_the_bank_keep_the_engineers_back() {
    let (mut world, captain, _) = army(river_width(true, 30..34), 1);
    for y in [16, 20, 24] {
        world
            .spawn_kind(PlayerId(1), UnitKind::Militia, at(36, y))
            .unwrap();
    }
    world.set_fog_disabled(true);
    march(&mut world, captain, at(48, 20));
    assert!(
        until(&mut world, 90, |w| crossing(w, captain)
            == Some(Crossing::Enemies)),
        "{:?}",
        world.captain_status(captain)
    );
    assert_eq!(bridges(&world), 0);
}

#[test]
fn only_one_idle_engineer_joins_each_captain_on_the_march() {
    let (mut world, captain, _) = army(river_width(true, 30..34), 0);
    let crew: Vec<_> = (0..12)
        .map(|n| {
            world
                .spawn_kind(ME, UnitKind::Engineer, at(14 + n % 3, 20 + n / 3))
                .unwrap()
        })
        .collect();
    let led = |w: &GameWorld| {
        crew.iter()
            .filter(|&&id| w.captain_controller(id) == Some(captain))
            .count()
    };
    // One its owner sent somewhere keeps to himself until ordered together.
    world.issue_move(crew[0], at(13, 26)).unwrap();
    world.captain_player_order(ME, &[crew[0]], None);
    advance(&mut world, 20 * 20);
    assert_eq!(led(&world), 0);
    march(&mut world, captain, at(24, 20));
    assert_eq!(led(&world), 1);
    assert_eq!(world.captain_controller(crew[0]), None);
    let companies = world.captain_status(captain).unwrap().companies;
    let engineers: Vec<_> = companies
        .iter()
        .flatten()
        .filter(|s| s.kind == crate::CompanyKind::Engineers)
        .map(|s| s.size)
        .collect();
    assert_eq!(engineers, [1]);
    let second = world.spawn_kind(ME, UnitKind::Captain, at(14, 14)).unwrap();
    assert_eq!(
        crew.iter()
            .filter(|&&id| world.captain_controller(id) == Some(second))
            .count(),
        1
    );
    assert_eq!(led(&world), 1);
    assert_eq!(world.captain_controller(crew[0]), None);
    assert_eq!(
        world.captain_status(captain).unwrap().counts,
        [6, 0, 0, 0, 0],
        "they fill no fighting role"
    );

    let (mut world, captain, _) = army(river_width(true, 30..34), 0);
    let lone = world
        .spawn_kind(ME, UnitKind::Engineer, at(14, 20))
        .unwrap();
    world.issue_move(lone, at(13, 26)).unwrap();
    world.captain_player_order(ME, &[lone], None);
    world
        .issue_player_formation_move(
            ME,
            &[lone, captain],
            aoe_core::Formation::Line,
            at(24, 20),
            false,
            false,
        )
        .unwrap();
    assert_eq!(world.captain_controller(lone), Some(captain));
}

#[test]
fn a_saved_army_still_waits_for_its_bridge() {
    let (mut world, captain, soldiers) = army(river_width(true, 30..34), 1);
    world.economy.players.get_mut(&ME).unwrap().stockpile.stone = 0;
    march(&mut world, captain, at(48, 20));
    assert!(until(&mut world, 90, |w| crossing(w, captain)
        == Some(Crossing::NoMaterials)));
    let (mut restored, _) =
        crate::game_world::tests::snapshot_roundtrip::roundtrip(&world, river_width(true, 30..34));
    assert_eq!(crossing(&restored, captain), Some(Crossing::NoMaterials));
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
        restored.captain_status(captain)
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
    let (mut world, captain, _) = army(river_width(true, 30..34), 1);
    march(&mut world, captain, at(48, 20));
    assert!(until(&mut world, 60, |w| crossing(w, captain)
        == Some(Crossing::Laying)));
    let here = world.unit(captain).unwrap().position.tile_floor();
    march(&mut world, captain, at(here.x - 1, here.y));
    world
        .issue_player_formation_move(
            ME,
            &[captain],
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
        assert_ne!(crossing(&world, captain), Some(Crossing::Laying));
    }
    assert_eq!(bridges(&world), 0);
    assert_eq!(
        world.economy.captains.armies[&captain].owner_march, None,
        "both legs are walked"
    );
}

#[test]
fn an_engineer_at_work_elsewhere_keeps_his_job_and_the_other_bridges() {
    let (mut world, captain, soldiers) = army(river_width(true, 30..34), 2);
    let busy = engineers(&world)
        .into_iter()
        .find(|&id| world.captain_of(id).is_none())
        .unwrap();
    let castle = world
        .issue_build(
            ME,
            &[busy],
            BuildingKind::Castle,
            TileCoord::new(14, 26),
            false,
        )
        .unwrap();
    march(&mut world, captain, at(48, 20));
    assert!(until(&mut world, 60, |w| crossing(w, captain)
        == Some(Crossing::Laying)));
    assert_eq!(world.economy.builders[&busy].building, castle);
    assert!(until(&mut world, 180, |w| across(w, &soldiers, 40) == 6));

    // Alone and busy he is not free for the river.
    let (mut world, captain, _) = army(river_width(true, 30..34), 1);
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
    march(&mut world, captain, at(48, 20));
    assert!(until(&mut world, 90, |w| crossing(w, captain)
        == Some(Crossing::NoEngineer)));
    assert_eq!(world.economy.builders[&busy].building, castle);
}

#[test]
fn an_army_of_ten_companies_still_takes_one_engineer() {
    let (mut world, captain, _) = army(river_width(true, 30..34), 0);
    // Six Militia are one company; nine of five fill the ten.
    for n in 0..45 {
        let ram = world
            .spawn_kind(ME, UnitKind::BatteringRam, at(14 + n % 9, 23 + n / 9))
            .unwrap();
        let ram = world.unit(ram).unwrap();
        world.claim_captain_unit(captain, ram);
    }
    let sizes = |w: &GameWorld, kind| -> Vec<_> {
        let companies = w.captain_status(captain).unwrap().companies;
        let of_kind = companies.iter().flatten().filter(|s| s.kind == kind);
        of_kind.map(|s| s.size).collect()
    };
    assert_eq!(sizes(&world, crate::CompanyKind::Siege), [5; 9]);
    for n in 0..2 {
        world
            .spawn_kind(ME, UnitKind::Engineer, at(18 + n, 13))
            .unwrap();
    }
    march(&mut world, captain, at(24, 20));
    assert_eq!(sizes(&world, crate::CompanyKind::Engineers), [1]);
    let ram = world
        .spawn_kind(ME, UnitKind::BatteringRam, at(14, 30))
        .unwrap();
    let ram = world.unit(ram).unwrap();
    world.claim_captain_unit(captain, ram);
    assert_eq!(sizes(&world, crate::CompanyKind::Siege), [5; 9]);
}

#[test]
fn an_army_of_two_hundred_soldiers_takes_one_engineer_on_top() {
    let (mut world, captain, _) = army(river_width(true, 30..34), 0);
    let mut claim = |kind, count: i32| {
        for n in 0..count {
            let id = world
                .spawn_kind(ME, kind, at(12 + n % 17, 9 + n / 17))
                .unwrap();
            let unit = world.unit(id).unwrap();
            world.claim_captain_unit(captain, unit);
        }
        world.economy.captains.armies[&captain].members.len()
    };
    assert_eq!(claim(UnitKind::Militia, 201), 200);
    assert_eq!(claim(UnitKind::Engineer, 11), 201);
    // Stop and Captain only reach every one of them.
    march(&mut world, captain, at(24, 20));
    world.stop_captain(captain);
    let members = &world.economy.captains.armies[&captain].members;
    assert!(members.iter().all(|&id| world.movement_order(id).is_none()));
}

#[test]
fn only_armed_imported_units_guard_a_bank() {
    use crate::civilisation::{CivilisationRules, ImportedUnit};
    for (attack, expected) in [(0, Crossing::Laying), (6, Crossing::Enemies)] {
        let (mut world, captain, _) = army(river_width(true, 30..34), 1);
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
        march(&mut world, captain, at(48, 20));
        assert!(
            until(&mut world, 90, |w| crossing(w, captain).is_some()),
            "{:?}",
            world.captain_status(captain)
        );
        assert_eq!(crossing(&world, captain), Some(expected), "attack {attack}");
    }
}

#[test]
fn a_tower_at_the_bank_keeps_the_engineers_back() {
    let (mut world, captain, _) = army(river_width(true, 30..34), 1);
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
    march(&mut world, captain, at(48, 20));
    assert!(
        until(&mut world, 90, |w| crossing(w, captain)
            == Some(Crossing::Enemies)),
        "{:?}",
        world.captain_status(captain)
    );
    assert_eq!(bridges(&world), 0);
}

#[path = "army/general.rs"]
mod general;
#[path = "army/survey.rs"]
mod survey;

#[test]
fn a_directly_ordered_engineer_finishes_first_even_if_selected_with_the_captain() {
    let (mut world, captain, troops) = army(river_width(true, 30..34), 1);
    let worker = engineers(&world)[0];
    assert_eq!(world.captain_controller(worker), Some(captain));
    let order = |w: &mut GameWorld, ids: &[EntityId], goal| {
        w.issue_player_formation_move(ME, ids, aoe_core::Formation::Line, goal, false, false)
            .unwrap();
    };
    order(&mut world, &[worker], at(13, 29));
    order(&mut world, &[captain, worker], at(48, 20));
    assert_eq!(world.captain_controller(worker), None);
    assert!(until(&mut world, 60, |w| {
        let tile = w.unit(worker).unwrap().position.tile_floor();
        tile.x <= 14 && tile.y >= 28
    }));
    assert!(until(&mut world, 180, |w| across(w, &troops, 40) == 6));
    assert_eq!(world.captain_controller(worker), Some(captain));
    assert_eq!(bridges(&world), 1);
}
