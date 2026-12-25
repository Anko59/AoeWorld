//! The combat cases of `ai/tests/test_navigation.py`: soldiers walk short land
//! hops, and soldiers in a fight are not recalled to exploration. Then what a
//! soldier on the march does when he is stopped or shot at.
use std::{cell::Cell, rc::Rc};

use aoe_sdk::{BuildingKind, EntityId, Order, UnitKind, UnitTask};

use super::{army_moves, populated, raider, spearmen, step};
use crate::blackboard::Blackboard;
use crate::brain::Brain;
use crate::config::Config;
use crate::context::{Context, OrderBudgetExhausted};
use crate::geometry::dist;
use crate::play::combat::CombatManager;
use crate::tests::fake::{
    FakeWorld, base, building, enemy, marching, soldier, under_attack, with_context,
};
use crate::tests::play::play;
use crate::view::{Tile, Unit};

#[test]
fn test_engaging_soldiers_are_not_recalled_to_exploration_in_the_same_decision() {
    let (mut units, buildings) = base(12);
    units.extend(spearmen(300, 14, (150, 150)));
    let mut world = populated(units, buildings, 27, 40);
    world.enemies = vec![enemy(900, UnitKind::Spearman, (153, 150))];
    let seat = play(&world, &mut Brain::new(Config::default()), &[]);
    assert!(seat.attacks().iter().any(|a| a.0 >= 300));
    assert!(seat.moves().iter().all(|m| m.0 < 300));
}

#[test]
fn test_far_rally_uses_short_land_hops_and_keeps_a_pause() {
    let (mut units, buildings) = base(12);
    units.push(soldier(300, (200, 55)));
    let world = |tick: u64| {
        let mut world = populated(units.clone(), buildings.clone(), 14, 30);
        world.tick = tick;
        world
    };
    let mut brain = Brain::new(Config::default());
    let seat = play(&world(100), &mut brain, &[]);
    let hops: Vec<_> = army_moves(&seat)
        .into_iter()
        .filter(|m| m.0 == 300)
        .collect();
    assert_eq!(hops.len(), 1);
    assert!(dist((200, 55), hops[0].1) <= 48.0);
    let seat = play(&world(120), &mut brain, &[]);
    assert!(army_moves(&seat).iter().all(|m| m.0 != 300));
    let mut blocked: FakeWorld = world(300);
    blocked.disconnected = true;
    let seat = play(&blocked, &mut brain, &[]);
    assert!(army_moves(&seat).iter().all(|m| m.0 != 300));
}

/// Raiders at a second town that nobody can walk to: the questions asked of
/// the world follow the raiders, not the raiders times the soldiers.
#[test]
fn a_squad_asks_once_about_raiders_it_cannot_reach() {
    let asked = |soldiers: u32| {
        let (mut units, mut buildings) = base(3);
        buildings.push(building(600, BuildingKind::TownCenter, (145, 150)));
        units.extend((0..soldiers).map(|id| soldier(300 + id, (145, 146))));
        let mut world = FakeWorld::new(units, buildings);
        world.enemies = vec![raider(800, (61, 52))];
        let across = |id: u32| enemy(900 + id, UnitKind::Pikeman, (156, 140 + id as i32));
        world.enemies.extend((0..20).map(across));
        world.route_fn = Some(Box::new(|from, to| {
            ((from.0 < 152) == (to.0 < 152)).then(|| FakeWorld::straight(from, to))
        }));
        let count = Rc::new(Cell::new(0));
        let counter = count.clone();
        world.known_fn = Some(Box::new(move |_| {
            counter.set(counter.get() + 1);
            true
        }));
        let sent = step(&world, &[], &mut Blackboard::default(), &Config::default());
        assert!(sent.attacks().iter().all(|(_, target)| *target < 900));
        count.get()
    };
    let (few, many) = (asked(5), asked(200));
    assert!(
        many < few + 200,
        "200 soldiers asked {many} times, 5 asked {few} times"
    );
}

type Rule = fn(&mut Context<'_>) -> Result<(), OrderBudgetExhausted>;

/// `recover_marches` as it was before it walked along its memory: each soldier
/// in turn is searched for in the tree, and written there.
fn recover_one_by_one(ctx: &mut Context<'_>) -> Result<(), OrderBudgetExhausted> {
    let army = ctx.army.clone();
    let live = |id: &u32| army.iter().any(|u| u.alive && u.id == *id);
    ctx.board.march_progress.retain(|id, _| live(id));
    let stall = ctx.config.march_stall_seconds * ctx.hz();
    let reach = f64::from(ctx.config.combat_engage_tiles);
    for unit in &army {
        let (id, tile) = (unit.id, unit.tile());
        let walks = unit.moving || unit.task == UnitTask::Moving;
        let fight = |e: &Unit| e.alive && dist(e.tile(), tile) <= reach;
        if !walks
            || unit.attack_target.is_some()
            || ctx.busy.contains(&id)
            || ctx.enemies.iter().any(fight)
        {
            ctx.board.march_progress.remove(&id);
            continue;
        }
        let now = (tile, ctx.tick);
        let progress = ctx.board.march_progress.entry(id).or_insert(now);
        if dist(progress.0, tile) >= 2.0 {
            *progress = now;
        }
        if ctx.tick - progress.1 >= stall {
            ctx.order_or_stop("stop", Order::Stop { unit: EntityId(id) })?;
            ctx.board.march_progress.remove(&id);
            ctx.board.marched.remove(&id);
            ctx.board.march_sent.remove(&id);
            let key = format!("march-alone:{id}");
            ctx.board.cool(&key, ctx.tick, 2 * stall);
            ctx.board.bump("marches_recovered");
        }
    }
    Ok(())
}

/// Random armies with dead, fighting, busy and standing soldiers, some beside
/// enemies, and memories of soldiers that are gone: the walk along the memory
/// writes, stops and gives up exactly where the search for each soldier did.
#[test]
fn marches_recover_as_when_every_soldier_was_searched_for() {
    let config = Config::default();
    let stall = config.march_stall_seconds * 20;
    let tick = 10_000;
    let mut roll = crate::tests::rolls(23);
    // Two places, enemies near the second only; a step apart is no progress.
    let mut near = |id: u32| -> (Tile, u64) {
        let place = if id % 4 < 2 { 60 } else { 90 };
        let tile = (place + roll(3) as i32, place + roll(3) as i32);
        (tile, roll(720_720))
    };
    let (mut stopped, mut cut) = (0, 0);
    for case in 0..400_u32 {
        let (_, dice) = near(0);
        let mut army = Vec::new();
        for id in 300..300 + (dice % 30) as u32 {
            let (tile, dice) = near(id);
            let man = if dice % 4 > 0 {
                marching(id, tile)
            } else {
                soldier(id, tile)
            };
            army.push(Unit {
                alive: dice / 4 % 12 > 0,
                attack_target: (dice / 48 % 10 == 0).then_some(900),
                ..man
            });
        }
        if case % 4 == 0 {
            army.reverse();
        }
        let mut world = FakeWorld::new(army, Vec::new());
        world.tick = tick;
        for id in 0..case % 3 {
            let mut foe = enemy(900 + id, UnitKind::Militia, (96, 92));
            foe.alive = near(id).1 % 3 > 0;
            world.enemies.push(foe);
        }
        let mut board = Blackboard::default();
        let mut busy = Vec::new();
        for id in 295..335 {
            let (tile, dice) = near(id);
            if dice % 3 > 0 {
                let since = tick - stall - 10 + dice / 3 % 20;
                board.march_progress.insert(id, (tile, since));
            }
            board.marched.insert(id, 7);
            board.march_sent.insert(id, (tile, tile, tile));
            if dice / 60 % 10 == 0 {
                busy.push(id);
            }
        }
        let limit = [0, 1, 2, 40][(near(0).1 % 4) as usize];
        let run = |rule: Rule| {
            let mut board = board.clone();
            let (done, seat) = with_context(&world, &[], &mut board, &config, |ctx| {
                ctx.order_limit = limit;
                ctx.busy.extend(&busy);
                rule(ctx)
            });
            let sent = (board.marched, board.march_sent, board.cooldowns);
            (done, seat.orders, board.march_progress, sent, board.stats)
        };
        let walked = run(|ctx| CombatManager::default().recover_marches(ctx));
        assert_eq!(walked, run(recover_one_by_one), "case {case}");
        stopped += walked.1.len();
        cut += usize::from(walked.0.is_err());
    }
    assert!(stopped > 100 && cut > 30, "{stopped} stopped, {cut} cut");
}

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
