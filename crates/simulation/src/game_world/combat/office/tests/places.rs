//! A hand weapon needs ground beside its enemy, in a held battle too.
use super::{alive, armies, at, look};
use crate::game_world::combat::tick::Goal;
use crate::{BuildingKind, DiplomaticStance, GameWorld, UnitKind};
use aoe_core::{
    EntityId, Formation, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition,
};

/// What two armies that march at each other lose, and the ticks from the first
/// wound until one of them is gone or a minute of the game has passed.
fn meet(kinds: [&[(UnitKind, i32)]; 2], watched: bool) -> ([usize; 2], u64) {
    let (mut world, sides) = armies(kinds, 10);
    look(&mut world, watched);
    for (side, men) in sides.iter().enumerate() {
        let to = world.unit(sides[1 - side][0]).unwrap().position;
        world
            .issue_formation_move(PlayerId(side as u16), men, Formation::Line, to, false, true)
            .unwrap();
    }
    let minute = 60 * u64::from(world.config().tick_hz);
    let mut ticks = 0;
    let mut first = None;
    let whole = |world: &GameWorld| {
        let mut men = sides.iter().flatten().filter_map(|&id| world.unit(id));
        men.all(|u| u.hp == u.max_hp)
    };
    while ticks < minute && sides.iter().all(|men| alive(&world, men) > 0) {
        world.advance();
        ticks += 1;
        if first.is_none() && !whole(&world) {
            first = Some(ticks);
        }
    }
    assert_eq!(world.combat.held.folded > 0, !watched);
    let lost = |men: &Vec<EntityId>| men.len() - alive(&world, men);
    let fought = ticks - first.expect("they met");
    ([lost(&sides[0]), lost(&sides[1])], fought)
}

/// Sixty men used to strike the nearest of twelve all at once, then the next:
/// the twelve lasted far longer than when somebody looked.
#[test]
fn a_crowd_beats_a_few_as_fast_as_when_watched() {
    let kinds: [&[(UnitKind, i32)]; 2] =
        [&[(UnitKind::ManAtArms, 60)], &[(UnitKind::Spearman, 12)]];
    let (watched, took) = meet(kinds, true);
    let (held, held_took) = meet(kinds, false);
    eprintln!("crowd: watched {watched:?} in {took}, held {held:?} in {held_took}");
    assert_eq!((watched[1], held[1]), (12, 12));
    assert!(held[0].abs_diff(watched[0]) <= 4);
    let pace = held_took as f64 / took as f64;
    assert!((0.6..=1.4).contains(&pace), "{pace:.2} times as long");
}

/// The rear ranks of two large armies strike nobody.
#[test]
fn large_armies_fight_along_their_front() {
    let kinds: [&[(UnitKind, i32)]; 2] =
        [&[(UnitKind::ManAtArms, 200)], &[(UnitKind::Militia, 160)]];
    let (watched, took) = meet(kinds, true);
    let (held, held_took) = meet(kinds, false);
    eprintln!("front: watched {watched:?} in {took}, held {held:?} in {held_took}");
    for side in 0..2 {
        let (held, watched) = (held[side] as f64, watched[side] as f64);
        assert!(
            (held - watched).abs() <= (0.3 * watched).max(8.0),
            "side {side} lost {held}, watched {watched}"
        );
    }
}

fn unwatched() -> GameWorld {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    look(&mut world, false);
    world
}

/// A man of player 1 at the first of `spots` and men of `comrades` at the
/// others, held in one battle with `against` militia of player 0 on one place;
/// how many of those find ground beside the first.
fn beside(spots: &[(i32, i32)], comrades: PlayerId, against: usize) -> usize {
    let mut world = unwatched();
    if comrades != PlayerId(1) {
        for (x, player) in [(20, PlayerId(1)), (200, comrades)] {
            world
                .place_town_center(player, TileCoord::new(x, 20))
                .unwrap();
        }
        for (from, to) in [(PlayerId(1), comrades), (comrades, PlayerId(1))] {
            world
                .set_diplomatic_stance(from, to, DiplomaticStance::Ally)
                .unwrap();
        }
    }
    let centre = at(100, 100);
    let men: Vec<_> = spots
        .iter()
        .enumerate()
        .map(|(n, &(x, y))| {
            let to = WorldPosition::new(centre.x + x, centre.y + y);
            let player = if n == 0 { PlayerId(1) } else { comrades };
            world.spawn_militia(player, to).unwrap()
        })
        .collect();
    let theirs: Vec<_> = (0..against)
        .map(|n| {
            let (x, y) = (n as i32 % 4, n as i32 / 4);
            world
                .spawn_militia(PlayerId(0), at(101 + x, 99 + y))
                .unwrap()
        })
        .collect();
    for &id in &theirs {
        world.issue_attack(PlayerId(0), id, men[0]).unwrap();
    }
    assert!(world.hold_clash(&theirs, &men));
    let battle = world.combat.held.members[&men[0]];
    let field = world.battle_field(battle);
    let mut places = world.battle_places(&field);
    let radius = UnitKind::Militia.collision_radius();
    let alone = theirs
        .iter()
        .filter(|_| places.take(&field, men[0], radius, 1) == 1)
        .count();
    // Nobody is sent to a man who is hemmed in.
    let unit = world.unit(theirs[0]).unwrap();
    let next = world.open_enemy(&field, &mut places, &unit, 1);
    assert_ne!(next.map(|n| n.0), Some(men[0]));
    assert!(next.is_none_or(|n| matches!(n.1, Goal::Unit(..))));
    alone
}

#[test]
fn six_of_its_size_stand_round_a_man_and_fewer_where_his_comrades_stand() {
    let own = PlayerId(1);
    assert_eq!(beside(&[(0, 0)], own, 9), 6);
    // An ally takes as much of the ground as a man of his own.
    for comrades in [own, PlayerId(2)] {
        assert_eq!(beside(&[(0, 0), (450, 0), (-450, 0)], comrades, 9), 3);
    }
    let ring = [
        (0, 0),
        (450, 0),
        (-450, 0),
        (225, 450),
        (-225, 450),
        (225, -450),
        (-225, -450),
    ];
    assert_eq!(beside(&ring, own, 9), 0);
}

/// Ten men meet one who stands beside a house: six fight him, the others go
/// for the house, and come back to him as the first fall. They used to wait,
/// then to stay on the house until it fell. Who was ordered onto it stays.
#[test]
fn who_finds_no_ground_beside_a_man_goes_for_the_house_until_there_is_some() {
    let mut world = unwatched();
    let man = world.spawn_militia(PlayerId(1), at(100, 100)).unwrap();
    let index = world.lookup[&man];
    world.units[index].state.hp = 1_000;
    let house = TileRect::from_xywh(100, 102, 2, 2);
    let house = world
        .insert_building(PlayerId(1), BuildingKind::House, house, true)
        .unwrap();
    let men: Vec<_> = (0..10)
        .map(|n| {
            world
                .spawn_militia(PlayerId(0), at(98 - n / 5, 98 + n % 5))
                .unwrap()
        })
        .collect();
    world.issue_attack(PlayerId(0), men[9], house).unwrap();
    assert!(world.hold_clash(&men, &[man, house]));
    let period = world.config.ticks(super::super::ROUND_TICKS);
    let round = |world: &mut GameWorld| {
        for _ in 0..period {
            world.tick.0 += 1;
            world.resolve_due_rounds(&mut Vec::new());
        }
        let on = |target| -> Vec<EntityId> {
            let living = men.iter().filter_map(|&id| world.unit(id));
            let on = living.filter(|u| u.hp > 0 && u.attack_target == Some(target));
            on.map(|u| u.id).collect()
        };
        (on(man), on(house))
    };
    let (front, razing) = round(&mut world);
    assert_eq!((front.len(), razing.len()), (6, 4));
    let fall = |world: &mut GameWorld, id: EntityId| {
        let index = world.lookup[&id];
        world.units[index].state.hp = 0;
    };
    fall(&mut world, front[0]);
    let (now, razing) = round(&mut world);
    assert_eq!((now.len(), razing.len()), (6, 3));
    for &id in &front[1..] {
        fall(&mut world, id);
    }
    let (now, razing) = round(&mut world);
    assert_eq!((now.len(), razing), (3, vec![men[9]]));
}

enum Enemy {
    /// He marches at the man who comes for him, and falls.
    HeadOn,
    /// He turns to the man who comes for him when his own enemy has fallen.
    Turns,
    House,
}

/// A man on his way to one enemy is sent to another: by how many ticks his
/// arrival misses that of one who starts where he has come to by then.
fn turned(enemy: Enemy) -> u64 {
    let (us, them) = (PlayerId(0), PlayerId(1));
    let mut world = unwatched();
    let man = world.spawn_militia(us, at(100, 100)).unwrap();
    let next = world.spawn_militia(them, at(100, 111)).unwrap();
    let first = if matches!(enemy, Enemy::House) {
        let house = TileRect::from_xywh(108, 99, 2, 2);
        world
            .insert_building(them, BuildingKind::House, house, true)
            .unwrap()
    } else {
        world.spawn_militia(them, at(108, 100)).unwrap()
    };
    world.issue_attack(us, man, first).unwrap();
    let mut side = vec![man];
    if matches!(enemy, Enemy::Turns) {
        side.push(world.spawn_militia(us, at(109, 100)).unwrap());
    }
    assert!(world.hold_clash(&side, &[first, next]));
    let held = &world.combat.held;
    let battle = held.members[&man];
    let mut member = held.battles[&battle].members[&man];
    let gone = member.from / 4;
    assert!(gone > 5);
    world.tick.0 = gone;
    match enemy {
        Enemy::HeadOn => {
            let index = world.lookup[&first];
            world.units[index].state.hp = 0;
            world.units[index].state.death_tick = Some(world.tick);
            world.combat.attackers.remove(&first);
        }
        Enemy::Turns => {
            let attacker = world.combat.attackers.get_mut(&first).unwrap();
            assert_eq!(attacker.target, side[1]);
            attacker.target = man;
        }
        Enemy::House => {
            world.remove_building(first);
        }
    }
    let unit = world.unit(man).unwrap();
    let mut come = unit.position;
    come.x += world.walked(&unit, gone) as i32;
    let goal = world.attack_goal(next, us).unwrap();
    // The next enemy may be on his way to him by now.
    let goal = world.met(man, next, goal);
    let (_, range) = world.native_attack_ranges(us, &world.unit_state_stats(&unit));
    let left = goal.distance_squared(come).isqrt();
    let arrival = gone + world.closing_ticks(&unit, next, left, range);
    world.replace_target(battle, man, next, goal, &mut member);
    // A second turn on the same spot starts from the same place.
    let again = member.from;
    world.replace_target(battle, man, next, goal, &mut member);
    assert!(again.abs_diff(member.from) <= 1);
    again.abs_diff(arrival)
}

/// Whoever turns to another enemy has walked his own part of the way, whether
/// or not the first walked towards him, then or now.
#[test]
fn who_turns_on_his_way_starts_from_where_he_has_come_to() {
    assert!(turned(Enemy::HeadOn) <= 1);
    assert!(turned(Enemy::Turns) <= 1);
    assert!(turned(Enemy::House) <= 1);
}

/// His first enemy was eight tiles away from where he came in. When that one
/// falls he takes the next beside him, not the one nearest to where he set
/// out: large armies walked back and forth instead of fighting.
#[test]
fn who_has_come_forward_takes_the_next_enemy_beside_him() {
    let (us, them) = (PlayerId(0), PlayerId(1));
    let mut world = unwatched();
    let man = world.spawn_militia(us, at(100, 100)).unwrap();
    let first = world.spawn_militia(them, at(108, 100)).unwrap();
    let behind = world.spawn_militia(them, at(100, 106)).unwrap();
    let beside = world.spawn_militia(them, at(108, 102)).unwrap();
    world.issue_attack(us, man, first).unwrap();
    assert!(world.hold_clash(&[man], &[first]));
    let battle = world.combat.held.members[&man];
    // The others join as men who only stand there.
    for &id in &[behind, beside] {
        world.join_battle(battle, id, &Default::default());
    }
    world.tick.0 = world.combat.held.battles[&battle].members[&man].from;
    falls(&mut world, first);
    rounds(&mut world, 1);
    assert_eq!(world.unit(man).unwrap().attack_target, Some(beside));
}

fn falls(world: &mut GameWorld, id: EntityId) {
    let index = world.lookup[&id];
    world.units[index].state.hp = 0;
    world.units[index].state.death_tick = Some(world.tick);
}

fn rounds(world: &mut GameWorld, count: u64) {
    for _ in 0..count * world.config.ticks(super::super::ROUND_TICKS) {
        world.tick.0 += 1;
        world.resolve_due_rounds(&mut Vec::new());
    }
}

/// The next enemy stands beside him, but came in fourteen tiles from where he
/// did himself: he left the battle and stood again where he had entered it.
#[test]
fn an_enemy_who_came_in_far_away_is_fought_where_he_stands() {
    let (us, them) = (PlayerId(0), PlayerId(1));
    let mut world = unwatched();
    let man = world.spawn_militia(us, at(100, 100)).unwrap();
    let first = world.spawn_militia(them, at(108, 100)).unwrap();
    let far = world.spawn_militia(them, at(114, 100)).unwrap();
    world.issue_attack(us, man, first).unwrap();
    assert!(world.hold_clash(&[man], &[first]));
    let battle = world.combat.held.members[&man];
    world.join_battle(battle, far, &Default::default());
    let entry = world.combat.held.battles.get_mut(&battle).unwrap();
    entry.members.get_mut(&far).unwrap().way.stands = at(106, 100);
    world.tick.0 = entry.members[&man].from;
    falls(&mut world, first);
    rounds(&mut world, 1);
    assert_eq!(world.unit(man).unwrap().attack_target, Some(far));
    // He stays with him in the rounds that follow.
    rounds(&mut world, 2);
    assert_eq!(world.combat.held.members.get(&man), Some(&battle));
}

/// The walk of a man who joins later used to end where his enemy was when the
/// fight began: he covered the ground his enemy had come to meet the others.
#[test]
fn who_joins_later_meets_his_enemy_where_he_stands_by_then() {
    let (us, them) = (PlayerId(0), PlayerId(1));
    let walk = |later: u64| {
        let mut world = unwatched();
        let first = world.spawn_militia(us, at(100, 100)).unwrap();
        let enemy = world.spawn_militia(them, at(109, 100)).unwrap();
        let second = world.spawn_militia(us, at(100, 101)).unwrap();
        world.issue_attack(us, first, enemy).unwrap();
        world.issue_attack(them, enemy, first).unwrap();
        assert!(world.hold_clash(&[first], &[enemy]));
        world.tick.0 += later;
        world.issue_attack(us, second, enemy).unwrap();
        assert!(world.hold_clash(&[second], &[enemy]));
        let held = &world.combat.held;
        let from = |id: EntityId| held.battles[&held.members[&id]].members[&id].from;
        (from(first), from(second) - later)
    };
    let (first, second) = walk(0);
    // The enemy comes half of the way, for the second man as for the first.
    assert!(second.abs_diff(first) * 5 <= first, "{first}, {second}");
    assert_eq!(walk(first / 2).1, second);
}
