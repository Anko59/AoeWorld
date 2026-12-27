//! A General-led army against the same army on a plain attack-move (#1934).
use super::*;
use aoe_core::{Seed, TileCoord, WorldConfig};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn an_unseen_enemy_chunk_needs_no_unit_reads_until_sight_reaches_it() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(41)).unwrap()).unwrap();
    let p = PlayerId(0);
    let general = w.spawn_kind(p, UnitKind::General, at(40, 40)).unwrap();
    let foe = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(65, 40))
        .unwrap();
    let chunk = aoe_core::ChunkCoord { x: 2, y: 1 };
    assert!(!w.vision.sees_chunk(p, chunk));
    let (_, scan, unseen) = w.general_survey(general).unwrap();
    assert_eq!(unseen.units, 0);

    let observer = w.spawn_kind(p, UnitKind::Militia, at(64, 40)).unwrap();
    assert!(w.vision.sees_chunk(p, chunk));
    assert!(w.unit_visible_to(p, foe));
    let (_, seen_scan, seen) = w.general_survey(general).unwrap();
    assert_eq!(scan, seen_scan);
    assert!(seen.units > 0);
    w.remove_unit(observer);
    assert!(!w.vision.sees_chunk(p, chunk));
    assert_eq!(w.general_survey(general).unwrap().2.units, 0);
    w.set_fog_disabled(true);
    assert!(w.vision.sees_chunk(p, aoe_core::ChunkCoord { x: 3, y: 3 }));
}

#[test]
fn general_survey_only_sees_a_revealed_enemy_spy() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(2133)).unwrap()).unwrap();
    let general = w
        .spawn_kind(PlayerId(0), UnitKind::General, at(60, 60))
        .unwrap();
    let spy = w
        .spawn_kind(PlayerId(1), UnitKind::Spy, at(61, 60))
        .unwrap();
    assert!(w.unit_visible_to(PlayerId(1), spy));
    assert!(w.general_survey(general).unwrap().0.enemies.is_empty());
    w.reveal_spy(spy);
    assert_eq!(w.general_survey(general).unwrap().0.enemies[0].id, spy);
}

#[derive(Debug, Default)]
struct Outcome {
    friends: usize,
    enemies: usize,
    ticks: u64,
    /// Share (percent) of the army within sight of the enemy when blows began.
    arrived_at_contact: usize,
    /// Share (percent) of the army closer to the enemy than the General then; 100 means he is last.
    ahead_of_general: usize,
    retreat_tick: Option<u64>,
    arrived_at_retreat: usize,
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
    let general = led.then(|| {
        let g = w
            .spawn_kind(PlayerId(0), UnitKind::General, at(35 - shift, 97))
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
            if let Some(g) = general.and_then(|g| w.unit(g)) {
                let cx = e.iter().map(|u| i64::from(u.position.x)).sum::<i64>() / e.len() as i64;
                let cy = e.iter().map(|u| i64::from(u.position.y)).sum::<i64>() / e.len() as i64;
                let centre = WorldPosition::new(cx as i32, cy as i32);
                let ahead = f
                    .iter()
                    .filter(|u| distance(u.position, centre) < distance(g.position, centre))
                    .count();
                out.ahead_of_general = share(ahead, f.len());
            }
        }
        if let Some(g) = general
            && out.retreat_tick.is_none()
            && w.general_status(g)
                .is_some_and(|s| s.state == GeneralState::Retreating)
        {
            out.retreat_tick = Some(w.tick.0);
            out.arrived_at_retreat = arrived(&w);
        }
    }
    out.friends = alive(&w, &friends).len();
    out.enemies = alive(&w, &enemies).len();
    out
}

/// Before #1934, on 150 a side the led army had 36% of its soldiers within
/// reach of the enemy when blows began (plain attack-move: 100%), the
/// General marched at the front, and 77 soldiers survived against 118.
/// One start decides nothing: a tile farther away the same battle ends up to
/// eight soldiers apart. So the survivors of eight starts are added up.
#[test]
fn a_led_army_fights_at_least_as_well_as_the_same_army_on_attack_move() {
    for size in [60, 120] {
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
                led.ahead_of_general >= 50,
                "{size}: the General stays at or behind the army's centre\n{led:?}"
            );
            assert_eq!(
                led.retreat_tick, None,
                "{size}: a winning army stays\n{led:?}"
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
}

#[test]
fn the_general_compares_whole_files_and_their_wounds_but_orders_only_heads() {
    fn choose(wound_friends: bool, wound_enemies: bool, close_enemy: bool) -> GeneralState {
        let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(2133)).unwrap()).unwrap();
        let us = PlayerId(0);
        let them = PlayerId(1);
        let g = w.spawn_kind(us, UnitKind::General, at(55, 60)).unwrap();
        let head = w.spawn_kind(us, UnitKind::Knight, at(56, 60)).unwrap();
        w.claim_general_unit(g, w.unit(head).unwrap());
        w.ranks.size = 60;
        w.enlist(head, 29).unwrap();
        for (i, s) in w.ranks.get(head).to_vec().iter().enumerate() {
            let unit = s.project(w.unit(head).unwrap());
            w.claim_general_unit(g, unit);
            if wound_friends {
                w.ranks.wound(head, i, unit.max_hp - 20, false);
            }
        }
        let mut enemies = Vec::new();
        if close_enemy {
            let enemy = w.spawn_kind(them, UnitKind::Knight, at(60, 60)).unwrap();
            w.enlist(enemy, 59).unwrap();
            let unit = w.unit(enemy).unwrap();
            if wound_enemies {
                for i in 0..59 {
                    w.ranks.wound(enemy, i, unit.max_hp - 1, false);
                }
            }
            enemies.push(unit);
        } else {
            for i in 0..12 {
                let enemy = w
                    .spawn_kind(them, UnitKind::Knight, at(60 + i % 4, 58 + i / 4))
                    .unwrap();
                enemies.push(w.unit(enemy).unwrap());
            }
        }
        let army = &w.economy.generals.armies[&g];
        assert_eq!(
            w.reinforcement_counts(g, PlayerId(0), army),
            [0, 0, 30, 0, 0]
        );
        let commander = w.unit(g).unwrap();
        let survey = survey::Survey {
            enemies,
            buildings: Vec::new(),
        };
        let decision = w.general_decision_view(commander, survey).unwrap().decide();
        w.apply_general_decision(
            commander,
            decision,
            &mut Vec::new(),
            &mut GeneralWork::default(),
        );
        let status = w.general_status(g).unwrap();
        assert_eq!(status.army_size, 30);
        assert_eq!(w.file_size(head), 30);
        status.state
    }
    // With full health the General is worth just under eight knights.
    // Thirty plus the General can face 12 individual knights but not 60.
    // At 20 HP per follower the whole army falls below one third health.
    // It still has more power than 12 knights, but should now withdraw.
    assert_eq!(choose(false, false, false), GeneralState::Fighting);
    assert_eq!(choose(true, false, false), GeneralState::Retreating);
    assert_eq!(choose(false, false, true), GeneralState::Retreating);
    assert_eq!(choose(false, true, true), GeneralState::Fighting);
}

#[test]
fn recruitment_includes_both_the_infantry_in_a_file_and_prepaid_archers() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(2133)).unwrap()).unwrap();
    let us = PlayerId(0);
    let g = w.spawn_kind(us, UnitKind::General, at(60, 60)).unwrap();
    let head = w.spawn_militia(us, at(61, 60)).unwrap();
    w.claim_general_unit(g, w.unit(head).unwrap());
    w.ranks.size = 10;
    w.enlist(head, 9).unwrap();
    for s in w.ranks.get(head).to_vec() {
        w.claim_general_unit(g, s.project(w.unit(head).unwrap()));
    }
    for i in 0..4 {
        let id = w.spawn_kind(us, UnitKind::Archer, at(63, 60 + i)).unwrap();
        w.claim_general_unit(g, w.unit(id).unwrap());
    }
    w.economy
        .generals
        .armies
        .get_mut(&g)
        .unwrap()
        .pending
        .insert(EntityId(500), UnitKind::Archer);
    for deploy in [false, true] {
        if deploy {
            w.deploy_file(head);
        }
        let army = &w.economy.generals.armies[&g];
        assert_eq!(w.general_status(g).unwrap().counts, [10, 4, 0, 0, 0]);
        assert_eq!(
            w.reinforcement_counts(g, PlayerId(0), army),
            [10, 5, 0, 0, 0]
        );
    }
}

#[test]
fn the_survey_skips_friendly_ground_and_clips_enemy_cells_to_sight() {
    use aoe_core::TileRect;
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(92)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let general = w
        .spawn_kind(PlayerId(0), UnitKind::General, at(60, 60))
        .unwrap();
    let house = |w: &mut GameWorld, owner, x, y| {
        w.insert_building(
            PlayerId(owner),
            crate::BuildingKind::House,
            TileRect::from_xywh(x, y, 2, 2),
            true,
        )
        .unwrap()
    };
    house(&mut w, 0, 62, 62);
    let (survey, _, visits) = w.general_survey(general).unwrap();
    assert!(survey.buildings.is_empty());
    assert_eq!(visits.tiles, 0);
    // One tile inside, one tile outside, and another house wholly outside
    // but in the very same indexed cell.
    let right = house(&mut w, 1, 72, 60);
    house(&mut w, 1, 75, 60);
    let left = house(&mut w, 1, 47, 60);
    let (survey, _, visits) = w.general_survey(general).unwrap();
    assert_eq!(survey.buildings, [right, left]);
    assert!(visits.tiles > 0 && visits.tiles < 625);
}

#[test]
fn skipping_a_friendly_chunk_preserves_the_next_survey_offset() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(94)).unwrap()).unwrap();
    let general = w
        .spawn_kind(PlayerId(0), UnitKind::General, at(62, 60))
        .unwrap();
    for _ in 0..1024 {
        w.spawn_kind(PlayerId(0), UnitKind::Militia, at(60, 60))
            .unwrap();
    }
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(65, 60))
        .unwrap();
    let (survey, scan, visits) = w.general_survey(general).unwrap();
    assert!(survey.enemies.is_empty());
    assert_eq!(scan.1, 1024);
    assert_eq!(visits.units, 0);
    w.economy.generals.armies.get_mut(&general).unwrap().scan = scan;
    let (survey, scan, _) = w.general_survey(general).unwrap();
    assert_eq!(scan, (0, 0));
    assert_eq!(survey.enemies[0].id, enemy);
}
