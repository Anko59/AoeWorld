//! A hand weapon needs ground beside its enemy, in a held battle too.
use super::{alive, armies, look};

use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, Formation, PlayerId};

/// What two armies lose in four battles that begin seven to ten tiles apart,
/// and how long these take. One battle alone says little: watched, and from
/// seven to fourteen tiles apart, the 200 below lose between 32 and 60 men.
fn meet(kinds: [&[(UnitKind, i32)]; 2], watched: bool) -> ([usize; 2], u64) {
    let battles = (7..=10).map(|gap| meet_from(kinds, gap, watched));
    battles.fold(([0; 2], 0), |(all, ticks), (lost, took)| {
        ([all[0] + lost[0], all[1] + lost[1]], ticks + took)
    })
}

/// What two armies that march at each other from `gap` tiles apart lose, and
/// the ticks from the first wound until one of them is gone or a minute of the
/// game has passed.
fn meet_from(kinds: [&[(UnitKind, i32)]; 2], gap: i32, watched: bool) -> ([usize; 2], u64) {
    let (mut world, sides) = armies(kinds, gap);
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
