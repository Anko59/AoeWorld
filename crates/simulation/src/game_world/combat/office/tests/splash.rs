//! Splash in held battles (#2034): a fighter with an area weapon hurts a
//! share of the opposing group around its target, as in detail combat.
use super::{at, look};
use crate::civilisation::{CivilisationRules, NativeBlast, NativeDamage};
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, Seed, WorldConfig};

fn hp(world: &GameWorld, ids: &[EntityId]) -> u32 {
    ids.iter()
        .filter_map(|&id| world.unit(id))
        .map(|u| u32::from(u.hp))
        .sum()
}

/// What a fight left: hit points the neighbours of the target lost, battles
/// folded, and bodies hurt by held splash.
struct Fight {
    neighbours_lost: u32,
    folded: u64,
    victims: u64,
}

/// Four `shooters` of player 0 on a tight block of twelve militia of player
/// 1, all told to strike its first man, for a hundred ticks. `radius` gives
/// the shooters a native blast of that many hundredths of a tile; zero
/// leaves their stock weapon.
fn splashed(shooter: UnitKind, watched: bool, radius: u16) -> Fight {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    if radius > 0 {
        let mut profile = CivilisationRules::new(1);
        profile.set_unit_damage(
            shooter,
            NativeDamage {
                blast: NativeBlast {
                    radius_hundredths: radius,
                    damage_hundredths: 100,
                    attack_level: 1,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        world.set_civilisation_rules(PlayerId(0), profile).unwrap();
    }
    let gap = if shooter == UnitKind::Knight { 97 } else { 94 };
    let shooters: Vec<_> = (0..4)
        .map(|n| {
            world
                .spawn_kind(PlayerId(0), shooter, at(gap, 98 + n))
                .unwrap()
        })
        .collect();
    let militia: Vec<_> = (0..12)
        .map(|n| {
            world
                .spawn_kind(PlayerId(1), UnitKind::Militia, at(103 + n / 4, 98 + n % 4))
                .unwrap()
        })
        .collect();
    look(&mut world, watched);
    for &id in &shooters {
        world.issue_attack(PlayerId(0), id, militia[0]).unwrap();
    }
    let start = hp(&world, &militia[1..]);
    for _ in 0..100 {
        world.advance();
    }
    Fight {
        neighbours_lost: start - hp(&world, &militia[1..]),
        folded: world.combat.held.folded,
        victims: world.held_splash_victims(),
    }
}

#[test]
fn a_held_battle_deals_the_splash_of_its_fighters_around_the_target() {
    let plain = splashed(UnitKind::Knight, false, 0);
    assert!(plain.folded > 0, "the unwatched fight was never held");
    assert_eq!(plain.victims, 0);
    let splash = splashed(UnitKind::Knight, false, 300);
    assert!(splash.folded > 0);
    assert!(splash.victims > 0);
    assert!(
        splash.neighbours_lost > plain.neighbours_lost + 8,
        "a held blast hurt no neighbours: {} against {}",
        splash.neighbours_lost,
        plain.neighbours_lost
    );
}

#[test]
fn held_splash_matches_the_watched_splash() {
    let extra = |watched| {
        let with = splashed(UnitKind::Knight, watched, 300).neighbours_lost;
        let without = splashed(UnitKind::Knight, watched, 0).neighbours_lost;
        f64::from(with.saturating_sub(without))
    };
    let (watched, held) = (extra(true), extra(false));
    eprintln!("splash damage beyond the plain hits: watched {watched}, held {held}");
    assert!(watched > 0.0 && held > 0.0);
    assert!(
        (0.5..=2.0).contains(&(held / watched)),
        "watched splash {watched}, held {held}"
    );
}

#[test]
fn held_onagers_throw_their_stones_into_the_group_like_watched_ones() {
    let watched = splashed(UnitKind::Onager, true, 0);
    let held = splashed(UnitKind::Onager, false, 0);
    eprintln!(
        "onager neighbours lost: watched {}, held {} ({} victims)",
        watched.neighbours_lost, held.neighbours_lost, held.victims
    );
    assert_eq!(watched.folded, 0);
    assert!(held.folded > 0 && held.victims > 0);
    assert!(watched.neighbours_lost > 0 && held.neighbours_lost > 0);
    let ratio = f64::from(held.neighbours_lost) / f64::from(watched.neighbours_lost);
    assert!((0.5..=2.0).contains(&ratio), "held/watched {ratio:.2}");
}
