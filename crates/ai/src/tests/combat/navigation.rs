//! The combat cases of `ai/tests/test_navigation.py`: soldiers walk short land
//! hops, and soldiers in a fight are not recalled to exploration. Then what a
//! soldier on the march does when he is stopped or shot at.

use aoe_sdk::{EntityId, Order, UnitKind};

use crate::blackboard::Blackboard;

use crate::config::Config;

use crate::play::combat::CombatManager;
use crate::tests::fake::{FakeWorld, enemy, marching, soldier, under_attack, with_context};

use crate::view::Unit;

/// Of both armies only the units the events name matter, in any order.
#[test]
fn a_soldier_hit_on_the_march_answers_an_attacker_he_sees_and_halts_for_others() {
    let mut army: Vec<Unit> = (300..308).map(|id| marching(id, (70, 70))).collect();
    army[3] = soldier(303, (70, 70));
    army[4].alive = false;
    army[5].attack_target = Some(900);
    let mut enemies: Vec<Unit> = (900..904)
        .map(|id| enemy(id, UnitKind::Archer, (75, 70)))
        .collect();
    enemies[1].alive = false;
    // 302 is hit by someone out of sight, 301 by nobody known, 307 by a dead
    // man. 303 stands, 304 is dead, 305 fights already and 306 is not hit.
    let events = [
        under_attack(302, Some(999), false, (70, 70)),
        under_attack(300, Some(902), false, (70, 70)),
        under_attack(303, None, false, (70, 70)),
        under_attack(304, Some(902), false, (70, 70)),
        under_attack(301, None, false, (70, 70)),
        under_attack(305, Some(902), false, (70, 70)),
        under_attack(307, Some(901), false, (70, 70)),
        under_attack(306, Some(902), true, (70, 70)),
    ];
    let stop = |id: u32| Order::Stop { unit: EntityId(id) };
    let attack = Order::Attack {
        unit: EntityId(300),
        target: EntityId(902),
    };
    let expected = [stop(302), attack, stop(301), stop(307)];
    for backwards in [false, true] {
        if backwards {
            army.reverse();
            enemies.reverse();
        }
        let mut world = FakeWorld::new(army.clone(), Vec::new());
        world.enemies = enemies.clone();
        let mut board = Blackboard::default();
        for id in 300..308 {
            board.march_progress.insert(id, ((70, 70), 5));
        }
        let config = Config::default();
        let (done, seat) = with_context(&world, &events, &mut board, &config, |ctx| {
            CombatManager::default().answer_fire(ctx)
        });
        done.expect("the order budget holds");
        assert_eq!(seat.orders, expected);
        assert_eq!(board.stats.get("fire_answered"), Some(&4));
        assert!(board.marched.keys().eq(&[301, 302, 307]));
        assert!(board.march_progress.keys().eq(&[303, 304, 305, 306]));
    }
}
