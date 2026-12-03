use aoe_sdk::{BuildingKind, EntityId, Order, UnitKind, UnitTask};

use super::{raider, spearmen, step};
use crate::blackboard::Blackboard;
use crate::config::Config;
use crate::tests::fake::{
    FakeWorld, base, building, enemy, foreign_building, marching, soldier, under_attack, unit_of,
    with_task,
};

#[test]
fn a_scout_incursion_gets_one_interceptor_on_sight() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (59, 52)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![enemy(800, UnitKind::Scout, (74, 52))];

    let sent = step(&world, &[], &mut Blackboard::default(), &Config::default());

    assert_eq!(sent.attacks(), vec![(300, 800)]);
    assert!(sent.formation_moves().is_empty());
}

#[test]
fn a_scout_in_close_contact_does_not_redirect_the_whole_local_army() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (59, 52)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![enemy(800, UnitKind::Scout, (60, 52))];

    let sent = step(&world, &[], &mut Blackboard::default(), &Config::default());

    assert_eq!(sent.attacks(), vec![(300, 800)]);
    assert!(sent.formation_moves().is_empty());
}

#[test]
fn a_scout_at_the_edge_can_draw_a_defender_from_the_other_side_of_town() {
    let (mut units, buildings) = base(3);
    let (x, y) = buildings[0].center();
    let cfg = Config::default();
    let radius = cfg.defend_radius;
    units.push(soldier(300, (x - radius + 3, y)));
    units.push(soldier(301, (x, y + 3 * radius)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![enemy(800, UnitKind::Scout, (x + radius - 1, y))];

    let sent = step(&world, &[], &mut Blackboard::default(), &cfg);

    assert_eq!(sent.attacks(), vec![(300, 800)]);
    assert!(sent.formation_moves().is_empty());
}

#[test]
fn a_town_scout_can_intercept_from_the_other_side_of_its_town() {
    let (mut units, buildings) = base(3);
    units.retain(|u| u.kind != UnitKind::Scout);
    let (x, y) = buildings[0].center();
    let cfg = Config::default();
    let radius = cfg.defend_radius;
    units.push(with_task(
        unit_of(300, UnitKind::Scout, (x - radius + 3, y)),
        UnitTask::Moving,
    ));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![enemy(800, UnitKind::Scout, (x + radius - 1, y))];

    let sent = step(&world, &[], &mut Blackboard::default(), &cfg);

    assert_eq!(sent.attacks(), vec![(300, 800)]);
    assert!(sent.formation_moves().is_empty());
}

#[test]
fn a_scout_already_outside_town_keeps_its_exploration_order() {
    let (mut units, buildings) = base(3);
    units.retain(|u| u.kind != UnitKind::Scout);
    let (x, y) = buildings[0].center();
    let cfg = Config::default();
    let radius = cfg.defend_radius;
    units.push(with_task(
        unit_of(300, UnitKind::Scout, (x - radius - 1, y)),
        UnitTask::Moving,
    ));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![enemy(800, UnitKind::Scout, (x + radius - 1, y))];

    let sent = step(&world, &[], &mut Blackboard::default(), &cfg);

    assert!(sent.orders.is_empty());
}

#[test]
fn cached_unreachable_raiders_do_not_starve_the_next_defence_target() {
    let (mut units, buildings) = base(3);
    units.push(soldier(300, (76, 52)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = (0..5)
        .map(|id| raider(800 + id, (54 + id as i32, 52)))
        .collect();
    world.enemies.push(raider(805, (67, 52)));
    world.route_fn = Some(Box::new(|from, to| {
        (to.0 > 62).then(|| FakeWorld::straight(from, to))
    }));
    let (mut board, cfg) = (Blackboard::default(), Config::default());
    assert!(step(&world, &[], &mut board, &cfg).attacks().is_empty());
    world.tick += 10;

    assert!(
        step(&world, &[], &mut board, &cfg)
            .attacks()
            .contains(&(300, 805))
    );
}

#[test]
fn a_visible_push_recalls_a_marching_army_before_the_first_hit() {
    let (mut units, buildings) = base(3);
    units.push(marching(300, (109, 52)));
    units.push(soldier(301, (59, 52)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![raider(800, (68, 52)), raider(801, (69, 52))];

    let sent = step(&world, &[], &mut Blackboard::default(), &Config::default());

    assert!(sent.attacks().contains(&(301, 800)));
    assert!(sent.formation_moves().iter().any(|order| order.0 == [300]));
}

#[test]
fn a_second_town_intercepts_its_raider_while_the_first_defence_continues() {
    let (mut units, mut buildings) = base(3);
    buildings.push(building(600, BuildingKind::TownCenter, (145, 150)));
    units.push(soldier(300, (59, 52)));
    units.push(soldier(301, (143, 148)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![raider(800, (61, 52))];
    let mut board = Blackboard::default();
    let cfg = Config::default();
    let first = step(&world, &[], &mut board, &cfg);
    assert!(first.attacks().contains(&(300, 800)));
    let first_raid = board.raid_tile;

    world
        .enemies
        .push(enemy(801, UnitKind::Pikeman, (150, 150)));
    world.tick += 1;
    let second = step(&world, &[], &mut board, &cfg);

    assert!(second.attacks().contains(&(301, 801)));
    assert!(
        second
            .formation_moves()
            .iter()
            .all(|(soldiers, ..)| !soldiers.contains(&301))
    );
    assert_eq!(board.raid_tile, first_raid);
}

#[test]
fn a_scout_does_not_cross_its_town_to_intercept_an_escorted_raider() {
    let (mut units, mut buildings) = base(3);
    units.retain(|unit| unit.kind != UnitKind::Scout);
    let second_town = building(600, BuildingKind::TownCenter, (145, 150));
    let (x, y) = second_town.center();
    buildings.push(second_town);
    units.push(soldier(300, (59, 52)));
    units.push(unit_of(301, UnitKind::Scout, (x - 19, y)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![raider(800, (61, 52))];
    let (mut board, cfg) = (Blackboard::default(), Config::default());
    let first = step(&world, &[], &mut board, &cfg);
    assert!(first.attacks().contains(&(300, 800)));

    world.enemies.extend([
        enemy(801, UnitKind::Scout, (x + 19, y)),
        raider(802, (x + 20, y)),
    ]);
    world.tick += 1;
    let second = step(&world, &[], &mut board, &cfg);

    assert_eq!(second.attacks(), vec![(300, 800)]);
}

#[test]
fn a_raided_worker_shelters_even_with_no_army_and_releases_after_the_raid() {
    let (mut units, mut buildings) = base(1);
    units[0] = with_task(units[0].clone(), UnitTask::Gathering);
    let center = buildings[0].id;
    buildings[0].garrison_capacity = 15;
    let worker = units[0].id;
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![raider(800, (55, 53))];
    let hit = under_attack(worker, Some(800), false, (54, 53));
    let mut board = Blackboard::default();
    let cfg = Config::default();
    let garrison = Order::Garrison {
        unit: EntityId(worker),
        building: EntityId(center),
    };

    assert!(
        step(&world, &[hit], &mut board, &cfg)
            .orders
            .contains(&garrison)
    );
    world.tick += 10;
    assert!(
        !step(&world, &[], &mut board, &cfg)
            .orders
            .contains(&garrison)
    );
    world.units.clear();
    world.buildings[0].garrison = vec![
        (worker, UnitKind::Villager, 20, 25),
        (90, UnitKind::Steward, 50, 50),
    ];
    let release = Order::Ungarrison {
        building: EntityId(center),
        unit: Some(EntityId(worker)),
    };
    assert!(
        !step(&world, &[], &mut board, &cfg)
            .orders
            .contains(&release)
    );

    world.enemies.clear();
    world.tick += 20 * 9;
    assert!(
        step(&world, &[], &mut board, &cfg)
            .orders
            .contains(&release)
    );
}

#[test]
fn counter_attack_leaves_for_the_raid_owner_within_seconds_of_clearance() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (57, 52)));
    let mut world = FakeWorld::new(units, buildings);
    let mut attacker_base = foreign_building(901, BuildingKind::TownCenter, (120, 55));
    attacker_base.owner = 2;
    world.enemy_buildings = vec![
        foreign_building(900, BuildingKind::TownCenter, (82, 52)),
        attacker_base,
    ];
    world.enemies = vec![raider(800, (66, 52))];
    let hit = under_attack(1, Some(800), false, (57, 52));
    let mut board = Blackboard::default();
    let cfg = Config::default();
    step(&world, &[hit], &mut board, &cfg);

    world.tick += 20 * 9;
    assert!(
        !step(&world, &[], &mut board, &cfg)
            .formation_moves()
            .iter()
            .any(|o| o.3)
    );
    world.enemies.clear();
    for soldier in world
        .units
        .iter_mut()
        .filter(|u| u.kind == UnitKind::Spearman)
    {
        soldier.moving = true;
        soldier.idle = false;
        soldier.task = UnitTask::Moving;
        board.marched.insert(soldier.id, world.tick);
    }
    world.tick += 20 * 9;
    let sent = step(&world, &[], &mut board, &cfg);

    assert_eq!(board.attack_target, Some(901));
    assert!(sent.formation_moves().iter().any(|o| o.3 && o.1.0 > 57));
    assert_eq!(board.stats.get("counter_attacks_launched"), Some(&1));
}

#[test]
fn loss_of_sight_of_a_raider_does_not_count_as_repelling_it() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (57, 52)));
    let mut world = FakeWorld::new(units, buildings);
    let raider = raider(800, (66, 52));
    let contact = raider.tile();
    world.enemies = vec![raider];
    let mut board = Blackboard::default();
    let cfg = Config::default();
    step(&world, &[], &mut board, &cfg);
    assert_eq!(board.counter_owner, Some(2));

    world.enemies.clear();
    world.visibility_fn = Some(Box::new(move |tile| {
        if tile == contact {
            aoe_sdk::Visibility::Explored
        } else {
            aoe_sdk::Visibility::Visible
        }
    }));
    world.tick += 20 * 9;
    let sent = step(&world, &[], &mut board, &cfg);

    assert!(sent.formation_moves().is_empty());
    assert_eq!(board.counter_owner, None);
}

#[test]
fn a_confirmed_raid_clearance_survives_the_camera_leaving() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (57, 52)));
    let mut world = FakeWorld::new(units, buildings);
    let mut attacker_base = foreign_building(901, BuildingKind::TownCenter, (120, 55));
    attacker_base.owner = 2;
    world.enemy_buildings = vec![attacker_base];
    let raider = raider(800, (66, 52));
    let contact = raider.tile();
    world.enemies = vec![raider];
    let mut board = Blackboard::default();
    let cfg = Config::default();
    step(&world, &[], &mut board, &cfg);

    world.enemies.clear();
    world.tick += 1;
    step(&world, &[], &mut board, &cfg);
    assert_eq!(board.stats.get("counter_attacks_launched"), None);

    world.visibility_fn = Some(Box::new(move |tile| {
        if tile == contact {
            aoe_sdk::Visibility::Explored
        } else {
            aoe_sdk::Visibility::Visible
        }
    }));
    world.tick = board.raid_until as u64 + 1;
    let sent = step(&world, &[], &mut board, &cfg);

    assert_eq!(board.attack_target, Some(901));
    assert!(sent.formation_moves().iter().any(|order| order.3));
    assert_eq!(board.stats.get("counter_attacks_launched"), Some(&1));
}

#[test]
fn a_raider_returning_invalidates_the_earlier_clearance() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (57, 52)));
    let mut world = FakeWorld::new(units, buildings);
    let raider = raider(800, (66, 52));
    world.enemies = vec![raider.clone()];
    let mut board = Blackboard::default();
    let cfg = Config::default();
    step(&world, &[], &mut board, &cfg);

    world.enemies.clear();
    world.tick += 1;
    step(&world, &[], &mut board, &cfg);
    world.enemies.push(raider);
    world.tick += 1;
    step(&world, &[], &mut board, &cfg);

    world.enemies.clear();
    world.visibility_fn = Some(Box::new(|_| aoe_sdk::Visibility::Explored));
    world.tick = board.raid_until as u64 + 1;
    let sent = step(&world, &[], &mut board, &cfg);

    assert_eq!(board.counter_owner, None);
    assert!(sent.formation_moves().is_empty());
}

#[test]
fn an_unseen_hit_on_a_defender_revokes_confirmed_raid_clearance() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (57, 52)));
    let mut world = FakeWorld::new(units, buildings);
    let mut attacker_base = foreign_building(901, BuildingKind::TownCenter, (120, 55));
    attacker_base.owner = 2;
    world.enemy_buildings = vec![attacker_base];
    let contact = (66, 52);
    world.enemies = vec![raider(800, contact)];
    let mut board = Blackboard::default();
    let cfg = Config::default();
    step(&world, &[], &mut board, &cfg);

    world.enemies.clear();
    world.tick += 1;
    step(&world, &[], &mut board, &cfg);
    assert!(board.raid_clear_confirmed);

    world.visibility_fn = Some(Box::new(move |tile| {
        if tile == contact {
            aoe_sdk::Visibility::Explored
        } else {
            aoe_sdk::Visibility::Visible
        }
    }));
    world.tick += 1;
    let hit = under_attack(300, Some(800), false, (57, 52));
    step(&world, &[hit], &mut board, &cfg);
    world.tick = board.raid_until as u64 + 1;
    let sent = step(&world, &[], &mut board, &cfg);

    assert_eq!(board.counter_owner, None);
    assert!(!sent.formation_moves().iter().any(|order| order.3));
}

#[test]
fn retaliation_uses_the_raiders_reachable_base_when_the_closer_one_is_cut_off() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 6, (57, 52)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![raider(800, (66, 52))];
    let mut board = Blackboard::default();
    let cfg = Config::default();
    step(&world, &[], &mut board, &cfg);

    let mut island = foreign_building(900, BuildingKind::TownCenter, (72, 50));
    island.owner = 2;
    let mut mainland = foreign_building(901, BuildingKind::TownCenter, (110, 50));
    mainland.owner = 2;
    let cut_off = island.center();
    world.enemy_buildings = vec![island, mainland];
    world.route_fn = Some(Box::new(move |from, to| {
        (to != cut_off).then(|| FakeWorld::straight(from, to))
    }));
    world.enemies.clear();
    world.tick += 20 * 9;
    let sent = step(&world, &[], &mut board, &cfg);

    assert_eq!(board.attack_target, Some(901));
    assert!(sent.formation_moves().iter().any(|o| o.3));
}

#[test]
fn a_scout_interceptor_leaves_distant_soldiers_free_to_fight() {
    let (mut units, buildings) = base(3);
    let mut interceptor = soldier(300, (59, 52));
    interceptor.attack_target = Some(800);
    interceptor.idle = false;
    units.push(interceptor);
    units.push(soldier(301, (110, 52)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemies = vec![
        enemy(800, UnitKind::Scout, (60, 52)),
        raider(801, (112, 52)),
    ];

    let sent = step(&world, &[], &mut Blackboard::default(), &Config::default());

    assert_eq!(sent.attacks(), vec![(301, 801)]);
}

#[test]
fn a_counter_redirects_soldiers_across_multiple_decisions() {
    use crate::tests::fake::with_context;

    let (mut units, buildings) = base(3);
    units.extend((300..306).map(|id| marching(id, (59, 52))));
    let mut world = FakeWorld::new(units, buildings);
    let mut target = foreign_building(900, BuildingKind::TownCenter, (70, 52));
    target.owner = 2;
    world.enemy_buildings = vec![target];
    let mut board = Blackboard {
        counter_until: world.tick as i64 + 100,
        counter_owner: Some(2),
        ..Blackboard::default()
    };
    let config = Config::default();

    let mut attacks = Vec::new();
    for _ in 0..6 {
        let (_, sent) = with_context(&world, &[], &mut board, &config, |ctx| {
            ctx.order_limit = 1;
            crate::play::combat::CombatManager::default().step(ctx)
        });
        attacks.extend(sent.attacks());
        world.tick += 1;
    }

    assert_eq!(attacks, (300..306).map(|id| (id, 900)).collect::<Vec<_>>());
    assert_eq!(board.stats.get("counter_attacks_launched"), Some(&1));
}
