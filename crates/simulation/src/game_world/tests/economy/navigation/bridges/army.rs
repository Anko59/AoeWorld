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
fn an_engineer_counts_as_three_builders_and_never_farms() {
    let time = |kind: UnitKind| {
        let (mut world, _, _) = army(river_width(true, 30..34), 0);
        let builder = world.spawn_kind(ME, kind, at(20, 28)).unwrap();
        let farm = world
            .issue_build(
                ME,
                &[builder],
                BuildingKind::Farm,
                TileCoord::new(22, 27),
                false,
            )
            .unwrap();
        let mut ticks = 0;
        while !world.building(farm).unwrap().is_complete() {
            advance(&mut world, 1);
            ticks += 1;
            assert!(ticks < 20 * 120, "{kind:?} finishes the farm");
        }
        advance(&mut world, 40);
        (ticks, world.unit(builder).unwrap().task)
    };
    let (villager, farming) = time(UnitKind::Villager);
    let (engineer, resting) = time(UnitKind::Engineer);
    assert!(engineer < villager, "{engineer} < {villager}");
    assert_ne!(farming, UnitTask::Idle);
    assert_eq!(resting, UnitTask::Idle);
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
