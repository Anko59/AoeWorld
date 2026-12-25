//! A hand weapon needs ground beside its enemy, in a held battle too.
use super::{alive, armies, at, look};
use crate::game_world::combat::tick::Goal;
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, Formation, PlayerId, Seed, WorldConfig, WorldPosition};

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

/// `men` of player 1 at `spots`, held in one battle with `against` militia
/// of player 0 on one place; how many of those find ground beside the first.
fn beside(spots: &[(i32, i32)], against: usize) -> usize {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    look(&mut world, false);
    let centre = at(100, 100);
    let men: Vec<_> = spots
        .iter()
        .map(|&(x, y)| {
            let to = WorldPosition::new(centre.x + x, centre.y + y);
            world.spawn_militia(PlayerId(1), to).unwrap()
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
    assert_eq!(beside(&[(0, 0)], 9), 6);
    assert_eq!(beside(&[(0, 0), (450, 0), (-450, 0)], 9), 3);
    let ring = [
        (0, 0),
        (450, 0),
        (-450, 0),
        (225, 450),
        (-225, 450),
        (225, -450),
        (-225, -450),
    ];
    assert_eq!(beside(&ring, 9), 0);
}
