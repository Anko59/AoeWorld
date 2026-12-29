//! `ai/tests/test_combat_orders.py`, second half: raids, recalls, defence and
//! contact. Every raid is reported by an `under_attack` event.

use aoe_sdk::{BuildingKind, Event, UnitKind, UnitTask};

use super::{house, ids, raider, spearmen, step};
use crate::blackboard::Blackboard;
use crate::config::Config;

use crate::play::combat::march::{Purpose, march};
use crate::tests::fake::{
    FakeWorld, base, building, enemy, marching, soldier, under_attack, with_context, with_task,
};
use crate::view::Unit;

/// `test_combat_orders.raid`: our Town Center hit at (55, 54) by a militia of
/// owner 2 (visible or not), with `soldiers` and three villagers.
fn raid(soldiers: &[Unit], tick: u64, raider_visible: bool) -> (FakeWorld, Event) {
    let (mut units, buildings) = base(3);
    units.extend(soldiers.to_vec());
    let victim = buildings[0].id;
    let mut world = FakeWorld::new(units, buildings);
    world.tick = tick;
    if raider_visible {
        world.enemies = vec![raider(901, (55, 54))];
    }
    (world, under_attack(victim, Some(901), true, (55, 54)))
}

#[test]
fn test_damage_to_a_town_center_recalls_only_unengaged_soldiers() {
    let mut soldiers: Vec<Unit> = (0..12).map(|i| marching(300 + i, (245, 220))).collect();
    soldiers[0].attack_target = Some(888);
    let (mut world, hit) = raid(&soldiers, 100, true);
    let mut board = Blackboard {
        attacking: true,
        attack_launch_size: soldiers.len() as u32,
        ..Blackboard::default()
    };
    let config = Config::default();
    let seat = step(&world, &[hit], &mut board, &config);

    let groups = seat.formation_moves();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].0, ids(&soldiers[1..]));
    let ((x, y), first) = (groups[0].1, &soldiers[0]);
    assert!(x < first.x && y < first.y, "recalled toward home");
    assert!(!groups[0].3, "a recall is not an attack-move");
    world.tick += 20 * config.march_pause_seconds + 1;
    let seat = step(&world, &[], &mut board, &config);
    assert!(seat.formation_moves().is_empty());
}

#[test]
fn test_repelled_raid_targets_the_attackers_base_over_a_closer_bystander() {
    let soldiers = spearmen(300, 15, (65, 60));
    let mut board = Blackboard::default();
    let config = Config::default();
    let (world, hit) = raid(&soldiers, 100, true);
    step(&world, &[hit], &mut board, &config);

    let (mut world, _) = raid(&soldiers, world.tick + 20 * 90, false);
    let bystander = house(880, (90, 65));
    let mut base_building = building(890, BuildingKind::TownCenter, (175, 165));
    base_building.mine = false;
    base_building.owner = 2;
    world.enemy_buildings = vec![bystander, base_building.clone()];
    let seat = step(&world, &[], &mut board, &config);

    assert_eq!(board.attack_target, Some(base_building.id));
    assert!(!seat.formation_moves().is_empty());
}

#[test]
fn test_a_stalled_march_engages_instead_of_stopping_for_route_recovery() {
    let (mut units, buildings) = base(3);
    let walker = marching(300, (120, 120));
    units.push(walker.clone());
    let mut world = FakeWorld::new(units, buildings);
    world.tick = 2_000;
    world.enemies = vec![enemy(801, UnitKind::Archer, (126, 120))];
    // The server can accept an attack even when the client has no exact terrain.
    world.route_fn = Some(Box::new(|_, _| None));
    let mut board = Blackboard {
        attacking: true,
        attack_launch_size: 1,
        ..Blackboard::default()
    };
    board.march_progress.insert(walker.id, (walker.tile(), 100));
    let seat = step(&world, &[], &mut board, &Config::default());

    assert_eq!(seat.attacks(), vec![(300, 801)]);
    assert!(seat.stops().is_empty());
}

#[test]
fn test_dense_contact_can_redirect_the_whole_group_in_one_order() {
    let (mut units, buildings) = base(3);
    let mut soldiers: Vec<Unit> = (0..64)
        .map(|i| with_task(soldier(300 + i, (120, 120)), UnitTask::Moving))
        .collect();
    soldiers[0].attack_target = Some(800);
    units.extend(soldiers.clone());
    let archer = enemy(800, UnitKind::Archer, (126, 120));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![archer.clone()];
    let seat = step(&world, &[], &mut Blackboard::default(), &Config::default());

    let groups = seat.formation_moves();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].0, ids(&soldiers[1..]));
    assert_eq!(groups[0].1, archer.tile());
    assert!(groups[0].3, "contact is an attack-move");
}

#[test]
fn test_an_attack_march_at_the_edge_of_known_land_goes_on_into_the_unknown() {
    let army = spearmen(300, 4, (170, 170));
    let (mut units, buildings) = base(3);
    units.extend(army.clone());
    let mut world = FakeWorld::new(units, buildings);
    world.known_fn = Some(Box::new(|tile| tile.0 <= 180));
    world.route_fn = Some(Box::new(|from, to| {
        (to.0 <= 180).then(|| FakeWorld::straight(from, to))
    }));
    // The edge it already stands on is the nearest known land to the goal.
    world.frontier_fn = Some(Box::new(|_, _| Some((171, 170))));
    let mut board = Blackboard::default();
    let (done, seat) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
        march(ctx, &army, (170, 170), (215, 215), Purpose::Attack)
    });
    done.expect("within budget");
    let sent: Vec<(i32, i32)> = seat.formation_moves().into_iter().map(|g| g.1).collect();
    assert_eq!(
        sent,
        vec![(215, 215)],
        "past its own edge, into the unknown"
    );
}
