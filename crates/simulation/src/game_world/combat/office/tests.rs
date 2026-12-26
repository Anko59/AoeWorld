//! Held battles: plausibility against detail combat (spec section 6), the
//! transition back to detail when a person looks, and the clash entry point.
mod clocks;
mod places;
mod reach;
mod splash;
mod targets;
use crate::{GameWorld, HumanView, UnitKind};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};

const SEAT: PlayerId = PlayerId(5);
const FIGHT: TileCoord = TileCoord::new(100, 100);

pub(super) fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

/// A person at `SEAT` looking at the fight, or far from it.
pub(super) fn look(world: &mut GameWorld, watched: bool) {
    let centre = if watched {
        FIGHT
    } else {
        TileCoord::new(220, 220)
    };
    world.set_human_seats(&[SEAT]);
    world.set_human_views(&[HumanView {
        player: SEAT,
        region: TileRect::from_xywh(centre.x - 16, centre.y - 10, 32, 20),
        unit_zoom: true,
    }]);
}

/// Two armies of `kinds` (with counts) facing each other `gap` tiles apart.
pub(super) fn armies(kinds: [&[(UnitKind, i32)]; 2], gap: i32) -> (GameWorld, [Vec<EntityId>; 2]) {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let mut sides = [Vec::new(), Vec::new()];
    for (side, army) in kinds.iter().enumerate() {
        let x = FIGHT.x + if side == 0 { -gap / 2 } else { gap - gap / 2 };
        let mut row = 0;
        for &(kind, count) in army.iter() {
            for n in 0..count {
                let back = if side == 0 { -(row / 8) } else { row / 8 };
                let y = FIGHT.y - 4 + row % 8;
                let _ = n;
                let id = world
                    .spawn_kind(PlayerId(side as u16), kind, at(x + back, y))
                    .unwrap();
                sides[side].push(id);
                row += 1;
            }
        }
    }
    (world, sides)
}

pub(super) fn alive(world: &GameWorld, ids: &[EntityId]) -> usize {
    ids.iter()
        .filter(|&&id| world.unit(id).is_some_and(|u| u.hp > 0))
        .count()
}

/// Losses of each side and the ticks until one side is gone.
fn fight(kinds: [&[(UnitKind, i32)]; 2], gap: i32, watched: bool) -> ([usize; 2], u32, u64) {
    let (mut world, sides) = armies(kinds, gap);
    look(&mut world, watched);
    for (mine, theirs) in [(&sides[0], &sides[1]), (&sides[1], &sides[0])] {
        for (n, &id) in mine.iter().enumerate() {
            let player = world.unit(id).unwrap().player;
            world
                .issue_attack(player, id, theirs[n % theirs.len()])
                .unwrap();
        }
    }
    let mut ticks = 0;
    while ticks < 12_000 && alive(&world, &sides[0]) > 0 && alive(&world, &sides[1]) > 0 {
        world.advance();
        ticks += 1;
    }
    let losses = [
        sides[0].len() - alive(&world, &sides[0]),
        sides[1].len() - alive(&world, &sides[1]),
    ];
    (losses, ticks, world.combat.held.folded)
}

const MELEE: [&[(UnitKind, i32)]; 2] = [
    &[(UnitKind::ManAtArms, 10), (UnitKind::Spearman, 6)],
    &[(UnitKind::Militia, 12), (UnitKind::Knight, 3)],
];
const MIXED: [&[(UnitKind, i32)]; 2] = [
    &[(UnitKind::Archer, 10), (UnitKind::Spearman, 8)],
    &[(UnitKind::Knight, 6), (UnitKind::Skirmisher, 8)],
];

const LARGE: [&[(UnitKind, i32)]; 2] = [
    &[
        (UnitKind::ManAtArms, 15),
        (UnitKind::Archer, 15),
        (UnitKind::Spearman, 10),
    ],
    &[
        (UnitKind::Knight, 10),
        (UnitKind::Skirmisher, 15),
        (UnitKind::Militia, 15),
    ],
];

/// The means of `fight` from five distances. The last men of an even fight
/// fall one way or the other when a single step of it changes.
fn fights(kinds: [&[(UnitKind, i32)]; 2], watched: bool) -> ([f64; 2], f64) {
    let mut sum = ([0.0; 2], 0.0);
    for gap in 5..10 {
        let (losses, ticks, folded) = fight(kinds, gap, watched);
        assert_eq!(folded > 0, !watched, "held only while nobody looks");
        sum.0[0] += losses[0] as f64 / 5.0;
        sum.0[1] += losses[1] as f64 / 5.0;
        sum.1 += f64::from(ticks) / 5.0;
    }
    sum
}

#[test]
fn an_unwatched_fight_ends_within_twenty_percent_of_the_watched_one() {
    for (name, armies) in [("melee", MELEE), ("mixed", MIXED), ("large", LARGE)] {
        let (watched, watched_ticks) = fights(armies, true);
        let (unwatched, unwatched_ticks) = fights(armies, false);
        let kills = |l: [f64; 2]| l[0] + l[1];
        let gap = (kills(unwatched) - kills(watched)) / kills(watched);
        eprintln!(
            "{name}: watched losses {watched:?} in {watched_ticks} ticks, \
             unwatched {unwatched:?} in {unwatched_ticks} ticks, kills gap {:.1}%",
            gap * 100.0
        );
        assert!(
            gap.abs() <= 0.2,
            "{name}: kills differ by {:.1}%",
            gap * 100.0
        );
        for side in 0..2 {
            let (w, u) = (watched[side], unwatched[side]);
            let size: i32 = armies[side].iter().map(|&(_, n)| n).sum();
            assert!(
                (u - w).abs() <= (0.2 * w).max(0.1 * f64::from(size)).max(2.0),
                "{name}: side {side} lost {u} held against {w} watched"
            );
        }
        let pace = unwatched_ticks / watched_ticks;
        assert!(
            (0.5..=1.5).contains(&pace),
            "{name}: the held fight took {pace:.2} times as long"
        );
    }
}

#[test]
fn a_held_battle_returns_to_detail_in_place_when_a_person_looks() {
    let (mut world, sides) = armies(MELEE, 2);
    look(&mut world, false);
    for (mine, theirs) in [(&sides[0], &sides[1]), (&sides[1], &sides[0])] {
        for (n, &id) in mine.iter().enumerate() {
            let player = world.unit(id).unwrap().player;
            world
                .issue_attack(player, id, theirs[n % theirs.len()])
                .unwrap();
        }
    }
    // The armies close in; the fight is held once they are in contact.
    for _ in 0..400 {
        world.advance();
        if world.combat.held.battle_count() > 0 {
            break;
        }
    }
    assert_eq!(world.combat.held.battle_count(), 1);
    for _ in 0..60 {
        world.advance();
    }
    let all: Vec<_> = sides.iter().flatten().copied().collect();
    let held: Vec<_> = all
        .iter()
        .map(|&id| world.unit(id).unwrap().position)
        .collect();
    let blows = world.combat.held.blows;
    assert!(blows > 0, "the held battle struck nothing");
    look(&mut world, true);
    world.advance();
    assert_eq!(world.combat.held.battle_count(), 0);
    assert_eq!(world.combat.held.dissolved, 1);
    // Nobody jumped: positions are those they were held at, one step at most.
    for (&id, before) in all.iter().zip(held) {
        let now = world.unit(id).unwrap().position;
        let step = i64::from((now.x - before.x).abs().max((now.y - before.y).abs()));
        assert!(
            step <= i64::from(aoe_core::FIXED_SUBUNITS_PER_TILE),
            "{id:?} jumped"
        );
    }
    // Detail combat goes on to the end.
    for _ in 0..4_000 {
        world.advance();
        if alive(&world, &sides[0]) == 0 || alive(&world, &sides[1]) == 0 {
            break;
        }
    }
    assert!(alive(&world, &sides[0]) == 0 || alive(&world, &sides[1]) == 0);
    assert_eq!(world.combat.held.blows, blows, "a watched fight was held");
}

#[test]
fn two_idle_groups_that_clash_unwatched_fight_it_out() {
    let (mut world, sides) = armies(MIXED, 3);
    look(&mut world, false);
    assert!(world.hold_clash(&sides[0], &sides[1]));
    let fighters = sides
        .iter()
        .flatten()
        .filter(|&&id| world.combat.attackers.contains_key(&id))
        .count();
    assert_eq!(fighters, sides[0].len() + sides[1].len());
    for _ in 0..12_000 {
        world.advance();
        if alive(&world, &sides[0]) == 0 || alive(&world, &sides[1]) == 0 {
            break;
        }
    }
    assert!(alive(&world, &sides[0]) == 0 || alive(&world, &sides[1]) == 0);
    assert!(world.combat.held.blows > 0);
    // A watched clash is refused and leaves the groups alone.
    let (mut world, sides) = armies(MIXED, 3);
    look(&mut world, true);
    assert!(!world.hold_clash(&sides[0], &sides[1]));
    assert!(world.combat.attackers.is_empty());
}

#[test]
fn held_battles_are_deterministic() {
    let run = || fight(MIXED, 6, false);
    assert_eq!(run(), run());
}

/// An attack-moving column of player 0 marching into idle defenders of player 1:
/// losses of each side, ticks until one is gone, and battles folded.
fn march(watched: bool) -> ([usize; 2], u32, u64) {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(3)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let column: Vec<_> = (0..12)
        .map(|n| {
            world
                .spawn_kind(
                    PlayerId(0),
                    UnitKind::ManAtArms,
                    at(40 + n % 3, 96 + n / 3 * 2),
                )
                .unwrap()
        })
        .collect();
    let guard: Vec<_> = (0..10)
        .map(|n| {
            world
                .spawn_kind(PlayerId(1), UnitKind::Militia, at(120 + n % 2, 95 + n))
                .unwrap()
        })
        .collect();
    world.set_human_seats(&[SEAT]);
    let region = if watched {
        TileRect::from_xywh(20, 70, 200, 60)
    } else {
        TileRect::from_xywh(200, 200, 32, 20)
    };
    world.set_human_views(&[HumanView {
        player: SEAT,
        region,
        unit_zoom: true,
    }]);
    world
        .issue_formation_move(
            PlayerId(0),
            &column,
            aoe_core::Formation::Line,
            at(200, 100),
            false,
            true,
        )
        .unwrap();
    let mut ticks = 0;
    while ticks < 12_000 && alive(&world, &column) > 0 && alive(&world, &guard) > 0 {
        world.advance();
        ticks += 1;
    }
    let losses = [
        column.len() - alive(&world, &column),
        guard.len() - alive(&world, &guard),
    ];
    assert_eq!(world.combat.held.group_clashes > 0, !watched);
    (losses, ticks, world.combat.held.folded)
}

#[test]
fn an_unwatched_army_that_meets_an_enemy_fights_it_as_a_held_battle() {
    let (watched, watched_ticks, folded) = march(true);
    assert_eq!(folded, 0);
    let (held, held_ticks, folded) = march(false);
    assert!(folded > 0, "the unwatched clash was never held");
    eprintln!("march: watched {watched:?} in {watched_ticks}, held {held:?} in {held_ticks}");
    let kills = |l: [usize; 2]| (l[0] + l[1]) as f64;
    let gap = (kills(held) - kills(watched)) / kills(watched);
    assert!(gap.abs() <= 0.2, "kills differ by {:.1}%", gap * 100.0);
}

#[test]
fn a_group_clash_takes_enemies_near_a_member_only_and_works_at_the_map_edge() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(5)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    look(&mut world, false);
    // Two soldiers far apart: an enemy in their box but 20 tiles from both.
    let group = [at(20, 20), at(40, 40)].map(|p| {
        world
            .spawn_kind(PlayerId(0), UnitKind::ManAtArms, p)
            .unwrap()
    });
    let far = world
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(20, 40))
        .unwrap();
    assert!(!world.hold_group_clash(&group));
    assert!(!world.combat.held.holds(far));
    // At the west edge the search square is clipped, not lost.
    let edge = world
        .spawn_kind(PlayerId(0), UnitKind::ManAtArms, at(3, 100))
        .unwrap();
    let foe = world
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(6, 100))
        .unwrap();
    assert!(world.hold_group_clash(&[edge]));
    assert!(world.combat.held.holds(foe));
}

/// Men-at-Arms and rams of player 0 razing a Barracks of player 1: ticks
/// until it falls, and battles folded.
fn siege(watched: bool) -> (u32, u64) {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(9)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let rect = TileRect::from_xywh(FIGHT.x + 2, FIGHT.y - 1, 3, 3);
    let barracks = world
        .insert_building(PlayerId(1), crate::BuildingKind::Barracks, rect, true)
        .unwrap();
    let mut crew = Vec::new();
    for n in 0..8 {
        crew.push(
            world
                .spawn_kind(
                    PlayerId(0),
                    UnitKind::ManAtArms,
                    at(FIGHT.x - 3, FIGHT.y - 4 + n),
                )
                .unwrap(),
        );
    }
    for n in 0..2 {
        crew.push(
            world
                .spawn_kind(
                    PlayerId(0),
                    UnitKind::BatteringRam,
                    at(FIGHT.x - 5, FIGHT.y + n * 2),
                )
                .unwrap(),
        );
    }
    look(&mut world, watched);
    for &id in &crew {
        world.issue_attack(PlayerId(0), id, barracks).unwrap();
    }
    let mut ticks = 0;
    while ticks < 20_000 && world.building(barracks).is_some_and(|b| b.hp > 0) {
        world.advance();
        ticks += 1;
    }
    (ticks, world.combat.held.folded)
}

#[test]
fn an_unwatched_siege_razes_a_building_in_about_the_watched_time() {
    let (watched, folded) = siege(true);
    assert_eq!(folded, 0);
    let (held, folded) = siege(false);
    assert!(folded > 0, "the unwatched siege was never held");
    assert!(watched < 20_000 && held < 20_000, "the barracks stood");
    let pace = f64::from(held) / f64::from(watched);
    assert!(
        (0.8..=1.25).contains(&pace),
        "razed in {held} ticks held against {watched} watched"
    );
}

#[test]
fn a_group_whose_neighbourhood_did_not_change_does_not_search_again() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(5)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    look(&mut world, false);
    let group = [at(100, 100), at(101, 100)].map(|p| {
        world
            .spawn_kind(PlayerId(0), UnitKind::ManAtArms, p)
            .unwrap()
    });
    // Near enough for the census, too far to clash.
    world
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(100, 125))
        .unwrap();
    let leader = group[0];
    let first = world
        .search_clash(group.to_vec(), Some(leader))
        .expect("first look searches");
    world.apply_clash_looks(vec![first]);
    assert_eq!(world.combat.held.clash_searches, 1);
    assert!(
        world.search_clash(group.to_vec(), Some(leader)).is_none(),
        "a no is asked twice"
    );
    // An enemy arriving in the neighbourhood changes what it read.
    world
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(100, 105))
        .unwrap();
    assert!(world.search_clash(group.to_vec(), Some(leader)).is_some());
}

#[test]
fn watched_attacks_search_for_a_free_contact_spot_even_at_a_distance() {
    for kind in [UnitKind::Champion, UnitKind::Arbalester] {
        let (mut world, [ours, theirs]) = armies([&[(kind, 1)], &[(UnitKind::Champion, 1)]], 24);
        let id = ours[0];
        let goal = world.attack_goal(theirs[0], PlayerId(0)).unwrap();
        let u = world.unit(id).unwrap();
        let (min, range) = world.native_attack_ranges(u.player, &world.unit_state_stats(&u));
        look(&mut world, true);
        let at = world.attack_search(id, &goal).unwrap().destination.unwrap();
        assert_eq!(world.route_metrics.field_rallies, 0);
        assert!((min * min..=range * range).contains(&goal.distance_squared(at)));

        let gap = i32::try_from(range / 1024).unwrap() + 6;
        let (mut world, [ours, theirs]) = armies([&[(kind, 1)], &[(UnitKind::Champion, 1)]], gap);
        let id = ours[0];
        let goal = world.attack_goal(theirs[0], PlayerId(0)).unwrap();
        look(&mut world, false);
        let at = world.attack_search(id, &goal).unwrap().destination.unwrap();
        assert_eq!(world.route_metrics.field_rallies, 1);
        assert!((min * min..=range * range).contains(&goal.distance_squared(at)));
        look(&mut world, true);
        let at = world.attack_search(id, &goal).unwrap().destination.unwrap();
        assert!((min * min..=range * range).contains(&goal.distance_squared(at)));
        assert_eq!(world.route_metrics.field_rallies, 1);
    }
}
