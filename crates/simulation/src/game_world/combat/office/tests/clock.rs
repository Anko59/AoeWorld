//! A held man banks weapon time only while he has somebody to strike, and
//! stands where he has walked to when his battle lets him go.
use super::{at, look};
use crate::{BuildingKind, GameWorld, UnitKind};
use aoe_core::{PlayerId, Seed, TileRect, WorldConfig};

const US: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

#[test]
fn held_walk_matches_the_distance_left_before_and_after_arrival() {
    use super::super::{Member, Way, walk::towards};
    let mut world = field(false);
    let out = at(75, 82);
    let id = world.spawn_kind(US, UnitKind::Champion, out).unwrap();
    let unit = world.unit(id).unwrap();
    for stands in [out, at(84, 86), at(71, 74)] {
        let mut member = Member {
            from: 100,
            charge: 0,
            way: Way { out, stands },
        };
        let dx = i64::from(stands.x - out.x);
        let dy = i64::from(stands.y - out.y);
        let length = (dx * dx + dy * dy).isqrt();
        for now in [0, 50, 99, 100, 101] {
            let left = world.walked(&unit, member.from.saturating_sub(now));
            let expected = if left >= length {
                out
            } else {
                towards(stands, out, left)
            };
            assert_eq!(world.reached(&unit, &member, now), expected);
        }
        member.from = u64::MAX;
        assert_eq!(world.reached(&unit, &member, 200), unit.position);
    }
}

fn field(watched: bool) -> GameWorld {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    look(&mut world, watched);
    world
}

/// A Champion razes a House beside an idle Villager and then turns on him.
/// The Villager fights back once he is struck. Returns the health of the
/// Champion when the Villager is dead.
fn raze_then_turn(watched: bool) -> u16 {
    let mut world = field(watched);
    let champion = world
        .spawn_kind(US, UnitKind::Champion, at(100, 100))
        .unwrap();
    let villager = world
        .spawn_kind(THEM, UnitKind::Villager, at(101, 101))
        .unwrap();
    let rect = TileRect::from_xywh(101, 98, 2, 2);
    let house = world
        .insert_building(THEM, BuildingKind::House, rect, true)
        .unwrap();
    world.issue_attack(US, champion, house).unwrap();
    if !watched {
        assert!(world.hold_clash(&[champion], &[house, villager]));
    }
    let mut turned = false;
    for _ in 0..12_000 {
        world.advance();
        let razed = world.building(house).is_none_or(|b| b.hp == 0);
        if !turned && razed && world.unit(champion).is_some_and(|u| u.hp > 0) {
            turned = true;
            if world.unit(villager).is_some_and(|u| u.hp > 0) {
                world.issue_attack(US, champion, villager).unwrap();
            }
        }
        if world.unit(villager).is_none_or(|u| u.hp == 0)
            || world.unit(champion).is_none_or(|u| u.hp == 0)
        {
            break;
        }
    }
    assert_eq!(world.combat.held.folded > 0, !watched);
    let left = world.unit(champion).map_or(0, |u| u.hp);
    assert!(left == 0 || world.unit(villager).is_none_or(|u| u.hp == 0));
    left
}

#[test]
fn a_man_held_idle_does_not_save_up_blows() {
    let watched = raze_then_turn(true);
    let held = raze_then_turn(false);
    eprintln!("champion left: watched {watched}, held {held}");
    assert!(
        held.abs_diff(watched) <= 15,
        "champion left with {held} held, {watched} watched"
    );
}

/// A Champion ten tiles away from an enemy who falls to another one before
/// he arrives. Returns how far east he stands then, in subunits.
fn late_comer(watched: bool) -> i32 {
    let mut world = field(watched);
    let near = world
        .spawn_kind(US, UnitKind::Champion, at(105, 100))
        .unwrap();
    let late = world
        .spawn_kind(US, UnitKind::Champion, at(96, 100))
        .unwrap();
    let enemy = world
        .spawn_kind(THEM, UnitKind::Spearman, at(106, 100))
        .unwrap();
    world.issue_attack(US, near, enemy).unwrap();
    world.issue_attack(US, late, enemy).unwrap();
    if !watched {
        assert!(world.hold_clash(&[near, late], &[enemy]));
    }
    for _ in 0..2_000 {
        world.advance();
        if world.unit(enemy).is_none_or(|u| u.hp == 0) {
            break;
        }
    }
    assert_eq!(world.combat.held.folded > 0, !watched);
    // A round or two to leave the battle.
    for _ in 0..40 {
        world.advance();
    }
    world.unit(late).unwrap().position.x
}

#[test]
fn a_man_let_go_stands_where_he_has_walked_to() {
    let watched = late_comer(true);
    let held = late_comer(false);
    eprintln!("late comer: watched {watched}, held {held}");
    assert!(
        (watched - held).abs() <= 3 * aoe_core::FIXED_SUBUNITS_PER_TILE / 2,
        "stands at {held} held, {watched} watched"
    );
}

/// An attack-moving column breaks through a guard to a man far behind it.
/// Returns the seconds until he is dead, a thousand if he lives.
fn breakthrough(watched: bool) -> u64 {
    let mut world = field(watched);
    let column: Vec<_> = (0..24)
        .map(|n| {
            world
                .spawn_kind(US, UnitKind::Champion, at(60 + n % 4, 97 + n / 4))
                .unwrap()
        })
        .collect();
    for n in 0..14 {
        let (kind, x) = if n % 2 == 0 {
            (UnitKind::Spearman, 90)
        } else {
            (UnitKind::Archer, 93)
        };
        world.spawn_kind(THEM, kind, at(x, 93 + n)).unwrap();
    }
    let behind = world
        .spawn_kind(THEM, UnitKind::Villager, at(125, 100))
        .unwrap();
    world
        .issue_formation_move(
            US,
            &column,
            aoe_core::Formation::Box,
            at(126, 100),
            false,
            true,
        )
        .unwrap();
    let hz = u64::from(world.config().tick_hz);
    for tick in 0..400 * hz {
        world.advance();
        if world.unit(behind).is_none_or(|u| u.hp == 0) {
            assert_eq!(world.combat.held.folded > 0, !watched);
            return tick / hz;
        }
    }
    assert_eq!(world.combat.held.folded > 0, !watched);
    1000
}

#[test]
fn a_column_comes_through_a_guard_as_far_as_a_watched_one() {
    let watched = breakthrough(true);
    let held = breakthrough(false);
    eprintln!("breakthrough: watched {watched}s, held {held}s");
    assert!(watched < 1000);
    assert!(
        held * 4 <= watched * 5 + 20 && watched * 4 <= held * 5 + 20,
        "arrived after {held}s held, {watched}s watched"
    );
}

/// A file of Champions walks up to a House in a held battle and is then let go
/// man by man, as at a truce. Each needs ground of his own.
#[test]
fn men_let_go_do_not_stand_in_each_other() {
    let mut world = field(false);
    let file: Vec<_> = (0..8)
        .map(|n| {
            world
                .spawn_kind(US, UnitKind::Champion, at(95 + n, 100))
                .unwrap()
        })
        .collect();
    let rect = TileRect::from_xywh(106, 99, 3, 3);
    let house = world
        .insert_building(THEM, BuildingKind::House, rect, true)
        .unwrap();
    for &id in &file {
        world.issue_attack(US, id, house).unwrap();
    }
    assert!(world.hold_clash(&file, &[house]));
    for _ in 0..200 {
        world.advance();
    }
    let before: Vec<_> = file
        .iter()
        .map(|&id| world.unit(id).unwrap().position)
        .collect();
    let mut changed = Vec::new();
    for &id in &file {
        world.release_held_attacker(id, &mut changed);
    }
    let after: Vec<_> = file
        .iter()
        .map(|&id| world.unit(id).unwrap().position)
        .collect();
    assert_ne!(before, after, "nobody had walked");
    let body = i64::from(2 * UnitKind::Champion.collision_radius());
    for (n, a) in after.iter().enumerate() {
        for b in &after[..n] {
            let (x, y) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
            assert!(x * x + y * y >= body * body / 2, "{a:?} stands in {b:?}");
        }
    }
}

/// A Champion walks at a man ten tiles off, is called off on the way and sent
/// again. Returns where he stood and the seconds until the man was dead.
fn called_off(watched: bool) -> (i32, u64) {
    let mut world = field(watched);
    let champion = world
        .spawn_kind(US, UnitKind::Champion, at(96, 100))
        .unwrap();
    let villager = world
        .spawn_kind(THEM, UnitKind::Villager, at(106, 100))
        .unwrap();
    world.issue_attack(US, champion, villager).unwrap();
    if !watched {
        assert!(world.hold_clash(&[champion], &[villager]));
    }
    let hz = u64::from(world.config().tick_hz);
    for _ in 0..4 * hz {
        world.advance();
    }
    world.cancel_attack(champion);
    let index = world.lookup[&champion];
    world.stop_movement(index);
    for _ in 0..5 * hz {
        world.advance();
    }
    let stood = world.unit(champion).unwrap().position.x;
    world.issue_attack(US, champion, villager).unwrap();
    for tick in 0..60 * hz {
        world.advance();
        if world.unit(villager).is_none_or(|u| u.hp == 0) {
            return (stood, tick / hz);
        }
    }
    (stood, 1000)
}

#[test]
fn a_man_called_off_stands_as_far_as_he_has_walked_and_no_further() {
    let (watched, took) = called_off(true);
    let (held, held_took) = called_off(false);
    eprintln!("called off: watched {watched} then {took}s, held {held} then {held_took}s");
    let tile = aoe_core::FIXED_SUBUNITS_PER_TILE;
    assert!(held > at(97, 100).x, "held stood at {held}");
    assert!(
        (watched - held).abs() <= 3 * tile / 2,
        "stood at {held} held, {watched} watched"
    );
    assert!(
        held_took.abs_diff(took) <= 4,
        "took {held_took}s held, {took}s watched"
    );
}

/// A Champion called into his Barracks on the way to a fight gets inside.
fn sheltered(watched: bool) -> bool {
    let mut world = field(watched);
    let rect = TileRect::from_xywh(92, 99, 3, 3);
    let barracks = world
        .insert_building(US, BuildingKind::TownCenter, rect, true)
        .unwrap();
    let champion = world
        .spawn_kind(US, UnitKind::Champion, at(95, 100))
        .unwrap();
    let villager = world
        .spawn_kind(THEM, UnitKind::Villager, at(106, 100))
        .unwrap();
    world.issue_attack(US, champion, villager).unwrap();
    if !watched {
        assert!(world.hold_clash(&[champion], &[villager]));
    }
    let hz = u64::from(world.config().tick_hz);
    for _ in 0..4 * hz {
        world.advance();
    }
    world.issue_garrison(US, champion, barracks).unwrap();
    for _ in 0..30 * hz {
        world.advance();
    }
    let inside = &world.building(barracks).unwrap().garrison;
    inside.iter().any(|g| g.unit.id == champion)
}

#[test]
fn a_man_ordered_to_shelter_from_a_held_fight_gets_inside() {
    assert!(sheltered(true));
    assert!(sheltered(false));
}

#[test]
fn a_march_of_held_men_is_planned_when_it_is_applied() {
    let mut world = field(false);
    let champion = world
        .spawn_kind(US, UnitKind::Champion, at(96, 100))
        .unwrap();
    let villager = world
        .spawn_kind(THEM, UnitKind::Villager, at(106, 100))
        .unwrap();
    world.issue_attack(US, champion, villager).unwrap();
    let march = [Some(crate::FormationMoveRequest {
        player: US,
        ids: &[champion],
        form: aoe_core::Formation::Line,
        destination: at(80, 100),
        queued: false,
        attack_move: false,
    })];
    assert!(world.prepare_formation_moves(&march)[0].is_some());
    assert!(world.hold_clash(&[champion], &[villager]));
    assert!(world.prepare_formation_moves(&march)[0].is_none());
}

/// An Arbalester held on his way to a far man, four seconds along.
fn marksman_on_his_way() -> (GameWorld, aoe_core::EntityId) {
    let mut world = field(false);
    let marksman = world
        .spawn_kind(US, UnitKind::Arbalester, at(96, 100))
        .unwrap();
    let villager = world
        .spawn_kind(THEM, UnitKind::Villager, at(108, 100))
        .unwrap();
    world.issue_attack(US, marksman, villager).unwrap();
    assert!(world.hold_clash(&[marksman], &[villager]));
    for _ in 0..4 * u64::from(world.config().tick_hz) {
        world.advance();
    }
    (world, marksman)
}

#[test]
fn an_attack_order_places_a_walking_man_first() {
    let (mut probe, marksman) = marksman_on_his_way();
    probe.halt_held(marksman);
    let come = probe.unit(marksman).unwrap().position;

    // Out of range of where he joined, in range of where he has walked to.
    let (mut world, marksman) = marksman_on_his_way();
    let stats = world.unit_stats(marksman).unwrap();
    let range = crate::game_world::navy::attack_range(&stats);
    let joined = world.unit(marksman).unwrap().position;
    let tile = i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
    let x = joined.x + i32::try_from(range + tile).unwrap();
    assert!(i64::from(x - come.x) < range, "walked only to {come:?}");
    let near = aoe_core::WorldPosition::new(x, joined.y);
    let second = world.spawn_kind(THEM, UnitKind::Villager, near).unwrap();
    world.issue_attack(US, marksman, second).unwrap();
    let unit = world.unit(marksman).unwrap();
    assert_eq!(unit.position, come);
    assert!(!unit.moving && !unit.planning, "he set out again");
}

#[test]
fn a_shift_queued_march_leaves_a_held_man_to_his_fight() {
    let (mut kept, marksman) = marksman_on_his_way();
    kept.halt_held(marksman);
    let come = kept.unit(marksman).unwrap().position;

    let (mut world, marksman) = marksman_on_his_way();
    let joined = world.unit(marksman).unwrap().position;
    let form = aoe_core::Formation::Line;
    world
        .issue_formation_move(US, &[marksman], form, at(80, 100), true, false)
        .unwrap();
    assert_eq!(world.unit(marksman).unwrap().position, joined);
    world.halt_held(marksman);
    assert_eq!(world.unit(marksman).unwrap().position, come);
}

#[test]
fn a_halt_between_rounds_keeps_the_weapon_time_since_the_last() {
    let mut world = field(false);
    let champion = world
        .spawn_kind(US, UnitKind::Champion, at(100, 100))
        .unwrap();
    let villager = world
        .spawn_kind(THEM, UnitKind::Villager, at(101, 100))
        .unwrap();
    world.issue_attack(US, champion, villager).unwrap();
    assert!(world.hold_clash(&[champion], &[villager]));
    let battle = world.combat.held.members[&champion];
    let (from, charge) = loop {
        world.advance();
        let member = world.combat.held.battles[&battle].members[&champion];
        if member.from < world.tick.0 {
            break (member.from, member.charge);
        }
    };
    let now = world.tick.0;
    let index = world.lookup[&champion];
    let stats = world.unit_stats(champion).unwrap();
    let period = u64::from(world.attack_period_ticks(stats.attack_period_centiseconds));
    world.halt_held(champion);
    let left = world.weapon_ready_tick(index).saturating_sub(now);
    assert_eq!(left, period.saturating_sub(charge + now - from));
}
