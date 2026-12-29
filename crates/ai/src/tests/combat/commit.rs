//! An army keeps the order it was given (#1928): a march is not renewed while
//! the soldiers stand where it found them, recruits that mustered at home join
//! the attack as a wave instead of piling up, and the stand-off tile of a
//! hidden target does not drift with the army.
use std::collections::BTreeSet;

use aoe_sdk::{EntityId, Order, UnitTask};

use super::{hidden, house, spearmen, step};
use crate::blackboard::Blackboard;
use crate::config::Config;
use crate::play::combat::CombatManager;

use crate::tests::fake::{FakeWorld, base, with_context};

#[test]
fn test_recruits_mustered_at_home_join_the_attack_as_a_wave() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 12, (150, 150)));
    let home = spearmen(400, 12, (60, 60));
    units.extend(home.clone());
    let mut world = FakeWorld::new(units, buildings);
    world.enemy_buildings = vec![hidden(house(901, (250, 250)))];
    let mut board = Blackboard {
        attacking: true,
        attack_launch_size: 12,
        attack_members: (300..312).collect(),
        ..Blackboard::default()
    };
    step(&world, &[], &mut board, &Config::default());
    let wave: BTreeSet<u32> = home.iter().map(|u| u.id).collect();
    assert!(wave.is_subset(&board.attack_members));
    assert_eq!(board.attack_launch_size, 24);
    assert_eq!(board.stats.get("attack_waves"), Some(&1));
}

#[test]
fn one_stuck_soldier_does_not_restart_the_whole_search() {
    let (mut units, buildings) = base(3);
    let mut army = spearmen(300, 3, (60, 60));
    army[0].task = UnitTask::Moving;
    army[0].idle = false;
    army[0].moving = true;
    units.extend(army.clone());
    let mut world = FakeWorld::new(units, buildings);
    let config = Config::default();
    let mut board = Blackboard::default();
    let combat = CombatManager::default();
    world.tick = 100;
    let (result, _) = with_context(&world, &[], &mut board, &config, |ctx| {
        combat.search(ctx, &army, (60, 60))
    });
    result.expect("within budget");
    board.march_progress.insert(300, ((60, 60), 100));
    world.tick += config.march_stall_seconds * 20 + 1;
    let (result, seat) = with_context(&world, &[], &mut board, &config, |ctx| {
        combat.recover_marches(ctx)?;
        combat.search(ctx, &army[1..], (60, 60))
    });
    result.expect("within budget");
    assert_eq!(
        seat.orders,
        vec![Order::Stop {
            unit: EntityId(300)
        }]
    );
    assert_eq!(board.search_index, 1);
    assert_eq!(board.stats.get("search_unreachable"), Some(&1));
}
