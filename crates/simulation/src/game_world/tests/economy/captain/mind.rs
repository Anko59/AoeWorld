//! Other minds lead through the same interface, against today's and against each other.
use super::*;
use crate::{
    ArmyMarch, CaptainActor, CaptainMind, CaptainOrder, CaptainPlan, CaptainView, RecruitView,
    TodaysCaptain,
};
use aoe_core::{Seed, WorldConfig};
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
};

/// Sends every company at its own nearest enemy, divides the first large one and keeps the
/// Captain where he is.
#[derive(Debug)]
struct Prongs;

impl CaptainMind for Prongs {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        if view.enemies.is_empty() {
            return TodaysCaptain.command(view);
        }
        let mut plan = CaptainPlan {
            state: Some(CaptainState::Fighting),
            ..Default::default()
        };
        if view.companies.len() < 4
            && let Some(large) = view.companies.iter().find(|c| c.soldiers.len() >= 4)
        {
            plan.split.push(large.leader);
        }
        for company in &view.companies {
            let from = company.soldiers[0].position;
            let nearest = view.enemies.iter().min_by_key(|e| {
                let x = i64::from(e.position.x - from.x);
                let y = i64::from(e.position.y - from.y);
                (x * x + y * y, e.id)
            });
            plan.orders.extend(nearest.map(|enemy| CaptainOrder {
                who: CaptainActor::Company(company.leader),
                to: enemy.position,
                attack_move: true,
            }));
        }
        plan.orders.push(CaptainOrder {
            who: CaptainActor::Captain,
            to: view.captain.position,
            attack_move: false,
        });
        plan
    }

    fn recruit(&self, view: &RecruitView) -> Vec<UnitKind> {
        TodaysCaptain.recruit(view)
    }
}

/// Gives no order at all.
#[derive(Debug)]
struct Stands;

impl CaptainMind for Stands {
    fn command(&self, _: &CaptainView) -> CaptainPlan {
        CaptainPlan::default()
    }

    fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
        Vec::new()
    }
}

const CANDIDATES: usize = 3;

/// `None` leaves the realm with the mind it has by itself.
fn candidate(n: usize) -> Option<Arc<dyn CaptainMind>> {
    match n {
        0 => None,
        1 => Some(Arc::new(Prongs)),
        _ => Some(Arc::new(Stands)),
    }
}

struct Played {
    hashes: Vec<[u8; 32]>,
    most_companies: [usize; 2],
}

/// Two mirrored armies, each Captain ordered to the middle of a plain.
fn play(minds: [Option<Arc<dyn CaptainMind>>; 2], workers: usize) -> Played {
    const TROOPS: [UnitKind; 8] = [
        UnitKind::Militia,
        UnitKind::Militia,
        UnitKind::Militia,
        UnitKind::Militia,
        UnitKind::Archer,
        UnitKind::Archer,
        UnitKind::Knight,
        UnitKind::Spearman,
    ];
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
            w.set_fog_disabled(true);
            let mut captains = Vec::new();
            for (side, mind) in minds.into_iter().enumerate() {
                let player = PlayerId(side as u16);
                if let Some(mind) = mind {
                    w.set_captain_mind(player, mind);
                }
                let direction = if side == 0 { -1 } else { 1 };
                for (i, &kind) in TROOPS.iter().enumerate() {
                    let position = at(
                        64 + direction * (16 + i as i32 / 4),
                        60 + 2 * (i as i32 % 4),
                    );
                    w.spawn_kind(player, kind, position).unwrap();
                }
                let captain = w
                    .spawn_kind(player, UnitKind::Captain, at(64 + direction * 20, 64))
                    .unwrap();
                captains.push(captain);
            }
            for (side, &captain) in captains.iter().enumerate() {
                w.issue_captain_pacify(PlayerId(side as u16), captain, at(64, 64))
                    .unwrap();
            }
            let mut played = Played {
                hashes: Vec::new(),
                most_companies: [0; 2],
            };
            for _ in 0..40 * w.config().tick_hz {
                w.advance();
                played.hashes.push(w.canonical_hash());
                for (most, &captain) in played.most_companies.iter_mut().zip(&captains) {
                    if let Some(status) = w.captain_status(captain) {
                        *most = (*most).max(status.companies.iter().flatten().count());
                    }
                }
            }
            played
        })
}

#[test]
fn every_candidate_meets_every_other_the_same_at_every_worker_count() {
    for left in 0..CANDIDATES {
        for right in 0..CANDIDATES {
            let one = play([candidate(left), candidate(right)], 1);
            for workers in [4, 6] {
                let many = play([candidate(left), candidate(right)], workers);
                assert_eq!(
                    one.hashes, many.hashes,
                    "{left} v {right}, {workers} workers"
                );
            }
        }
    }
}

#[test]
fn a_second_mind_for_one_side_changes_that_fight() {
    let today = play([None, None], 1);
    let named = play(
        [Some(Arc::new(TodaysCaptain)), Some(Arc::new(TodaysCaptain))],
        1,
    );
    assert_eq!(today.hashes, named.hashes, "today's mind is the default");
    let prongs = play([None, candidate(1)], 1);
    let stands = play([None, candidate(2)], 1);
    assert_ne!(today.hashes, prongs.hashes);
    assert_ne!(today.hashes, stands.hashes);
    assert_ne!(prongs.hashes, stands.hashes);
    assert!(
        prongs.most_companies[1] > today.most_companies[1],
        "the second mind divided a company: {:?} against {:?}",
        prongs.most_companies,
        today.most_companies
    );
}

/// Remembers which enemies it was shown and how often it was asked.
#[derive(Debug, Default)]
struct Witness(Mutex<BTreeSet<EntityId>>, Mutex<usize>);

impl CaptainMind for Witness {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        *self.1.lock().unwrap() += 1;
        let mut seen = self.0.lock().unwrap();
        seen.extend(view.enemies.iter().map(|e| e.id));
        CaptainPlan::default()
    }

    fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
        Vec::new()
    }
}

#[test]
fn a_mind_is_shown_only_the_enemies_its_company_sees() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let witness = Arc::new(Witness::default());
    w.set_captain_mind(PlayerId(0), witness.clone());
    w.spawn_kind(PlayerId(0), UnitKind::Captain, at(30, 30))
        .unwrap();
    let near = w
        .spawn_kind(PlayerId(1), UnitKind::Villager, at(34, 30))
        .unwrap();
    let far = w
        .spawn_kind(PlayerId(1), UnitKind::Villager, at(90, 90))
        .unwrap();
    let spy = w
        .spawn_kind(PlayerId(1), UnitKind::Spy, at(32, 32))
        .unwrap();
    for _ in 0..3 * w.config().tick_hz {
        w.advance();
    }
    let seen = witness.0.lock().unwrap();
    assert!(seen.contains(&near));
    assert!(!seen.contains(&far));
    assert!(!seen.contains(&spy), "an unrevealed spy is nobody's enemy");
}

#[test]
fn another_mind_leaves_the_players_man_alone() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    w.set_captain_mind(PlayerId(0), Arc::new(Prongs));
    let men: Vec<_> = (0..3)
        .map(|i| soldier(&mut w, UnitKind::Militia, 30 + i, 30))
        .collect();
    soldier(&mut w, UnitKind::Captain, 30, 32);
    w.issue_player_formation_move(
        PlayerId(0),
        &men[..1],
        aoe_core::Formation::Line,
        at(30, 70),
        false,
        false,
    )
    .unwrap();
    let goal = w.movement_goal(men[0]);
    assert!(goal.is_some());
    w.spawn_kind(PlayerId(1), UnitKind::Villager, at(37, 30))
        .unwrap();
    for _ in 0..3 * w.config().tick_hz {
        w.advance();
    }
    assert_eq!(w.movement_goal(men[0]), goal);
}

#[test]
fn a_held_captain_asks_no_mind() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let witness = Arc::new(Witness::default());
    w.set_captain_mind(PlayerId(0), witness.clone());
    let captain = soldier(&mut w, UnitKind::Captain, 30, 30);
    w.issue_captain_move(PlayerId(0), captain, at(50, 30))
        .unwrap();
    for _ in 0..3 * w.config().tick_hz {
        w.advance();
    }
    assert_eq!(*witness.1.lock().unwrap(), 0);
}

/// Turns aside from every march.
#[derive(Debug, Default)]
struct Aside(Mutex<Vec<WorldPosition>>);

impl CaptainMind for Aside {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        let Some(leg) = view.leg else {
            return CaptainPlan::default();
        };
        self.0.lock().unwrap().push(leg);
        CaptainPlan {
            march: Some(ArmyMarch {
                to: at(30, 60),
                engineer: true,
            }),
            ..Default::default()
        }
    }

    fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
        Vec::new()
    }
}

#[test]
fn a_detour_does_not_change_where_the_player_sent_the_army() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let aside = Arc::new(Aside::default());
    w.set_captain_mind(PlayerId(0), aside.clone());
    for i in 0..3 {
        soldier(&mut w, UnitKind::Militia, 30 + i, 30);
    }
    let captain = soldier(&mut w, UnitKind::Captain, 30, 32);
    w.issue_captain_pacify(PlayerId(0), captain, at(80, 30))
        .unwrap();
    for _ in 0..5 * w.config().tick_hz {
        w.advance();
    }
    let legs = aside.0.lock().unwrap();
    assert!(legs.len() > 2);
    assert!(legs.iter().all(|&leg| leg == legs[0]), "{legs:?}");
}

#[test]
fn the_mind_chooses_what_the_army_trains() {
    #[derive(Debug)]
    struct Spears;
    impl CaptainMind for Spears {
        fn command(&self, view: &CaptainView) -> CaptainPlan {
            TodaysCaptain.command(view)
        }

        fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
            vec![UnitKind::Spearman]
        }
    }
    let mut queued = Vec::new();
    let minds: [Arc<dyn CaptainMind>; 2] = [Arc::new(Spears), Arc::new(Stands)];
    for mind in minds {
        let (mut w, _) = setup();
        let barracks = w
            .insert_building(
                PlayerId(0),
                BuildingKind::Barracks,
                TileRect::from_xywh(110, 80, 3, 3),
                true,
            )
            .unwrap();
        w.set_captain_mind(PlayerId(0), mind);
        let captain = soldier(&mut w, UnitKind::Captain, 105, 105);
        w.issue_captain_training(PlayerId(0), captain, true)
            .unwrap();
        decide(&mut w);
        queued.push(
            w.building(barracks)
                .unwrap()
                .production_queue
                .front()
                .and_then(|entry| entry.kind.unit()),
        );
    }
    assert_eq!(queued, [Some(UnitKind::Spearman), None]);
}
