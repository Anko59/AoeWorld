//! The minute's record for the server's owner: losses, fights, land and work.
use super::super::fights::{Fallen, Fights};
use super::*;
use crate::UnitKind;
use aoe_core::TileCoord;

const MINUTE: u64 = 60 * aoe_core::REFERENCE_HZ as u64;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn fallen(x: i32, y: i32, owner: u16, killer: u16) -> Fallen {
    Fallen {
        at: TileCoord::new(x, y),
        owner: PlayerId(owner),
        killer: Some(PlayerId(killer)),
        value: 60,
    }
}

#[test]
fn deaths_close_in_place_and_time_are_one_fight() {
    let mut fights = Fights::default();
    fights.fell(100, &fallen(100, 100, 0, 1));
    // The next square, and half a minute later.
    fights.fell(100 + MINUTE / 2, &fallen(150, 100, 1, 0));
    // Elsewhere at the same time.
    fights.fell(100 + MINUTE / 2, &fallen(900, 900, 2, 3));
    let told = fights.told(0, MINUTE);
    assert_eq!(told.len(), 2);
    assert_eq!((told[0].dead, told[0].from), (2, 100));
    assert_eq!(told[0].places, [250, 200]);
    let side = told[0].sides[&PlayerId(0)];
    assert_eq!((side.lost, side.killed), (1, 1));
    assert_eq!((side.value_lost, side.value_killed), (60, 60));

    // It goes on over the minute and keeps its number and its dead.
    fights.fell(100 + MINUTE, &fallen(120, 100, 0, 1));
    let on = fights.told(MINUTE, 2 * MINUTE);
    assert_eq!(on.len(), 1, "a fight without a new death is not told again");
    assert_eq!((on[0].number, on[0].dead), (told[0].number, 3));

    // The same place after a longer pause is another fight.
    fights.fell(5 * MINUTE, &fallen(100, 100, 0, 1));
    let next = fights.told(2 * MINUTE, 5 * MINUTE);
    assert_eq!((next.len(), next[0].dead), (1, 1));
    assert_ne!(next[0].number, told[0].number);
}

#[test]
fn a_minute_tells_the_losses_since_the_minute_before() {
    let (mut world, _) = GameWorld::default_with_village(Seed(24));
    let (own, enemy) = (PlayerId(0), PlayerId(1));
    world.start_match_statistics(None);
    let killer = world
        .spawn_kind(own, UnitKind::Militia, at(80, 80))
        .unwrap();
    let victim = world
        .spawn_kind(enemy, UnitKind::Militia, at(81, 80))
        .unwrap();
    let first = world.take_minute_statistics().unwrap();
    let realm = first.realms.iter().find(|r| r.player == own).unwrap();
    assert!(!realm.buildings.is_empty());
    assert!(realm.units.contains(&(UnitKind::Militia as u16, 1)));
    let villagers = realm
        .units
        .iter()
        .find(|(kind, _)| *kind == UnitKind::Villager as u16);
    assert_eq!(
        villagers.map(|(_, count)| *count),
        Some(realm.work.iter().sum()),
        "every villager has one kind of work"
    );
    assert!(first.fights.is_empty());

    world.advance();
    let melee = crate::DamageKind::Melee;
    world.resolve_hit((killer, own), victim, 1000, 0, melee, &mut Vec::new());
    let second = world.take_minute_statistics().unwrap();
    let of = |minute: &MinuteStatistics, player| {
        let row = minute.realms.iter().find(|r| r.player == player);
        row.cloned().unwrap_or_default()
    };
    let (won, lost) = (of(&second, own), of(&second, enemy));
    assert!(won.value_destroyed > 0);
    assert_eq!(won.value_destroyed, lost.value_lost);
    assert_eq!((won.kills, lost.losses), (1, 1));
    assert_eq!(second.fights.len(), 1);
    assert_eq!(second.fights[0].places, [81, 80]);
    assert_eq!(second.fights[0].sides[&own].killed, 1);

    world.advance();
    let third = world.take_minute_statistics().unwrap();
    assert_eq!(of(&third, own).value_destroyed, 0);
    assert_eq!(of(&third, own).kills, 1, "kills count from the beginning");
    assert!(third.fights.is_empty());
}

#[test]
fn recording_the_minutes_never_changes_the_game() {
    let play = |recorded: bool| {
        let (mut world, _) = GameWorld::default_with_village(Seed(24));
        world.start_match_statistics(None);
        for tick in 0..200 {
            world.advance();
            if recorded && tick % 20 == 0 {
                world.take_minute_statistics().unwrap();
            }
        }
        world.canonical_hash()
    };
    assert_eq!(play(true), play(false));
}

#[test]
fn a_pact_needs_both_realms_and_a_war_only_one() {
    use crate::DiplomaticStance::{Ally, Enemy, Neutral};
    let mut world = GameWorld::new(Default::default()).unwrap();
    let seats = [0, 1, 2].map(PlayerId);
    for (n, player) in seats.into_iter().enumerate() {
        let site = TileCoord::new(100 + 100 * n as i32, 100);
        world.initialize_village(player, site).unwrap();
    }
    world.start_match_statistics(None);
    let pacts = |world: &mut GameWorld| world.take_minute_statistics().unwrap().pacts;
    let [a, b, c] = seats;
    world.set_diplomatic_stance(a, b, Neutral).unwrap();
    assert_eq!(pacts(&mut world), []);
    world.set_diplomatic_stance(b, a, Neutral).unwrap();
    world.set_diplomatic_stance(c, b, Ally).unwrap();
    assert_eq!(pacts(&mut world), [(a, b, Neutral), (b, c, Ally)]);
    world.set_diplomatic_stance(b, a, Enemy).unwrap();
    assert_eq!(pacts(&mut world)[0], (a, b, Enemy));
}
