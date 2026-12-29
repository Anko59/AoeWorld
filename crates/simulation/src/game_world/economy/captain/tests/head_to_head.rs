//! A Captain-led army against the same army on a plain attack-move (#1934).
use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn captain_survey_only_sees_a_revealed_enemy_spy() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(2133)).unwrap()).unwrap();
    let captain = w
        .spawn_kind(PlayerId(0), UnitKind::Captain, at(60, 60))
        .unwrap();
    let spy = w
        .spawn_kind(PlayerId(1), UnitKind::Spy, at(61, 60))
        .unwrap();
    assert!(w.unit_visible_to(PlayerId(1), spy));
    assert!(w.captain_survey(captain).unwrap().0.enemies.is_empty());
    w.reveal_spy(spy);
    assert_eq!(w.captain_survey(captain).unwrap().0.enemies[0].id, spy);
}

#[derive(Debug, Default)]
struct Outcome {
    friends: usize,
    enemies: usize,
    ticks: u64,
    /// Share (percent) of the army within sight of the enemy when blows began.
    arrived_at_contact: usize,
    /// Share (percent) of the army closer to the enemy than the Captain then; 100 means he is last.
    ahead_of_captain: usize,
}

const MIX: [UnitKind; 6] = [
    UnitKind::Militia,
    UnitKind::Archer,
    UnitKind::Spearman,
    UnitKind::Knight,
    UnitKind::Militia,
    UnitKind::Archer,
];

fn share(part: usize, whole: usize) -> usize {
    part * 100 / whole.max(1)
}

/// The friends start `shift` tiles farther away.
fn battle(led: bool, size: i32, shift: i32) -> Outcome {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let mut friends = Vec::new();
    let mut enemies = Vec::new();
    for n in 0..size {
        let (x, y) = (n % 10, n / 10);
        let kind = MIX[(n % 6) as usize];
        friends.push(
            w.spawn_kind(PlayerId(0), kind, at(30 - shift + x, 90 + y))
                .unwrap(),
        );
        enemies.push(
            w.spawn_kind(PlayerId(1), kind, at(140 + x, 90 + y))
                .unwrap(),
        );
    }
    let mut ordered = friends.clone();
    let captain = led.then(|| {
        let g = w
            .spawn_kind(PlayerId(0), UnitKind::Captain, at(35 - shift, 97))
            .unwrap();
        ordered.push(g);
        g
    });
    let goal = at(140 + 5, 90 + size / 20);
    w.issue_player_formation_move(
        PlayerId(0),
        &ordered,
        aoe_core::Formation::Line,
        goal,
        false,
        true,
    )
    .unwrap();
    let mut out = Outcome::default();
    let mut contact = false;
    let alive = |w: &GameWorld, ids: &[EntityId]| {
        ids.iter()
            .filter_map(|&id| w.unit(id))
            .filter(|u| u.hp > 0)
            .collect::<Vec<_>>()
    };
    let arrived = |w: &GameWorld| {
        let f = alive(w, &friends);
        let e = alive(w, &enemies);
        let near = f
            .iter()
            .filter(|u| {
                e.iter()
                    .any(|v| distance(u.position, v.position) <= (14 * 1024_i64).pow(2))
            })
            .count();
        share(near, f.len())
    };
    for _ in 0..4000 {
        w.advance();
        let f = alive(&w, &friends);
        let e = alive(&w, &enemies);
        if f.is_empty() || e.is_empty() {
            break;
        }
        out.ticks = w.tick.0;
        let hurt = f.iter().chain(&e).any(|u| u.hp < u.max_hp);
        if hurt && !contact {
            contact = true;
            out.arrived_at_contact = arrived(&w);
            if let Some(g) = captain.and_then(|g| w.unit(g)) {
                let cx = e.iter().map(|u| i64::from(u.position.x)).sum::<i64>() / e.len() as i64;
                let cy = e.iter().map(|u| i64::from(u.position.y)).sum::<i64>() / e.len() as i64;
                let centre = WorldPosition::new(cx as i32, cy as i32);
                let ahead = f
                    .iter()
                    .filter(|u| distance(u.position, centre) < distance(g.position, centre))
                    .count();
                out.ahead_of_captain = share(ahead, f.len());
            }
        }
        if let Some(g) = captain {
            assert!(
                w.captain_status(g).is_some(),
                "the leader survived the fight"
            );
            assert!(
                f.iter()
                    .all(|u| u.stance != aoe_core::CombatStance::NoAttack)
            );
        }
    }
    out.friends = alive(&w, &friends).len();
    out.enemies = alive(&w, &enemies).len();
    out
}

/// Before #1934, on 150 a side the led army had 36% of its soldiers within
/// reach of the enemy when blows began (plain attack-move: 100%), the
/// Captain marched at the front, and 77 soldiers survived against 118.
/// One start decides nothing: a tile farther away the same battle ends up to
/// eight soldiers apart. So the survivors of eight starts are added up.
#[test]
fn a_led_army_fights_at_least_as_well_as_the_same_army_on_attack_move() {
    let size = 60;
    let (mut survivors, mut ticks) = ([0; 2], [0; 2]);
    for shift in 0..8 {
        let led = battle(true, size, shift);
        let plain = battle(false, size, shift);
        assert_eq!(
            (led.enemies, plain.enemies),
            (0, 0),
            "{size}: both win\n{led:?}\n{plain:?}"
        );
        assert!(
            led.arrived_at_contact >= 90,
            "{size}: the led army arrives together\n{led:?}"
        );
        assert!(
            led.ahead_of_captain >= 50,
            "{size}: the Captain stays at or behind the army's centre\n{led:?}"
        );
        for (n, one) in [&led, &plain].into_iter().enumerate() {
            survivors[n] += one.friends;
            ticks[n] += one.ticks;
        }
    }
    assert!(
        survivors[0] * 100 >= survivors[1] * 95,
        "{size}: survivors {survivors:?}"
    );
    assert!(
        ticks[0] * 100 <= ticks[1] * 105,
        "{size}: time to win {ticks:?}"
    );
}

#[test]
fn dense_contact_resumes_after_the_visit_limit() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(2133)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let captain = w
        .spawn_kind(PlayerId(0), UnitKind::Captain, at(60, 60))
        .unwrap();
    for _ in 0..1100 {
        w.spawn_kind(PlayerId(1), UnitKind::Militia, at(61, 60))
            .unwrap();
    }
    let (first, visits) = w.captain_survey(captain).unwrap();
    assert_eq!(visits.units, 1024);
    w.economy.captains.armies.get_mut(&captain).unwrap().scan = visits.next;
    let (second, visits) = w.captain_survey(captain).unwrap();
    assert_eq!(visits.next, (0, 0));
    let contacts: BTreeSet<_> = first
        .enemies
        .iter()
        .chain(&second.enemies)
        .map(|u| u.id)
        .collect();
    assert_eq!(contacts.len(), 1100);
}
