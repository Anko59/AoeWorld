//! The player's march against a mind that wants something else.
use super::*;
use crate::{
    ArmyMarch, CaptainActor, CaptainMind, CaptainOrder, CaptainPlan, CaptainView, RecruitView,
};
use aoe_core::{Seed, WorldConfig};
use std::sync::{Arc, Mutex};

const SENT: (i32, i32) = (60, 30);

#[derive(Debug, Clone, Copy)]
enum Wish {
    /// Marches the army to a far point and the Captain alone to the leg.
    Detour,
    /// Turns a few tiles aside once, then marches on.
    ShortDetour,
    CaptainAside,
    /// Marches the army and sends its first company elsewhere in the same plan.
    Split,
    Nothing,
}

#[derive(Debug)]
struct Wilful {
    wish: Wish,
    legs: Mutex<Vec<WorldPosition>>,
}

impl CaptainMind for Wilful {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        let Some(leg) = view.leg else {
            return CaptainPlan::default();
        };
        let mut legs = self.legs.lock().unwrap();
        legs.push(leg);
        let march = |to| Some(ArmyMarch { to, engineer: true });
        let order = |who, to| CaptainOrder {
            who,
            to,
            attack_move: true,
        };
        match self.wish {
            Wish::Detour => CaptainPlan {
                march: march(at(30, 60)),
                orders: vec![order(CaptainActor::Captain, leg)],
                ..Default::default()
            },
            Wish::ShortDetour => CaptainPlan {
                march: march(if legs.len() == 1 { at(60, 40) } else { leg }),
                ..Default::default()
            },
            Wish::CaptainAside if legs.len() == 1 => CaptainPlan {
                march: march(leg),
                ..Default::default()
            },
            Wish::CaptainAside => CaptainPlan {
                orders: vec![order(CaptainActor::Captain, at(26, 34))],
                ..Default::default()
            },
            Wish::Split => CaptainPlan {
                march: march(leg),
                orders: view
                    .companies
                    .first()
                    .map(|c| order(CaptainActor::Company(c.leader), at(30, 70)))
                    .into_iter()
                    .collect(),
                ..Default::default()
            },
            Wish::Nothing => CaptainPlan::default(),
        }
    }

    fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
        Vec::new()
    }
}

/// Three militia and two archers sent thirty tiles to the right.
fn march(wish: Wish) -> (GameWorld, Arc<Wilful>, EntityId, Vec<EntityId>) {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    let mind = Arc::new(Wilful {
        wish,
        legs: Mutex::default(),
    });
    w.set_captain_mind(PlayerId(0), mind.clone());
    let mut men: Vec<_> = (0..3)
        .map(|i| soldier(&mut w, UnitKind::Militia, 30, 28 + 2 * i))
        .collect();
    men.extend((0..2).map(|i| soldier(&mut w, UnitKind::Archer, 28, 28 + 2 * i)));
    let captain = soldier(&mut w, UnitKind::Captain, 26, 30);
    w.issue_captain_pacify(PlayerId(0), captain, at(SENT.0, SENT.1))
        .unwrap();
    (w, mind, captain, men)
}

fn run(w: &mut GameWorld, seconds: u32) {
    for _ in 0..seconds * w.config().tick_hz {
        w.advance();
    }
}

fn arrives(w: &mut GameWorld, mind: &Wilful, captain: EntityId, men: &[EntityId]) {
    run(w, 150);
    assert_eq!(w.economy.captains.armies[&captain].owner_march, None);
    for &man in men {
        let p = w.unit(man).unwrap().position;
        let off = (p.x - at(SENT.0, SENT.1).x).abs() + (p.y - at(SENT.0, SENT.1).y).abs();
        assert!(off <= 14 * 1024, "{man:?} ended at {p:?}");
    }
    let legs = mind.legs.lock().unwrap();
    assert!(legs.iter().all(|&leg| leg == legs[0]), "{legs:?}");
}

#[test]
fn a_mind_that_keeps_turning_aside_still_ends_at_the_players_goal() {
    let (mut w, mind, captain, men) = march(Wish::Detour);
    arrives(&mut w, &mind, captain, &men);
}

#[test]
fn a_short_detour_does_not_become_the_march() {
    let (mut w, mind, captain, men) = march(Wish::ShortDetour);
    arrives(&mut w, &mind, captain, &men);
}

#[test]
fn a_company_sent_elsewhere_in_a_march_plan_comes_back_to_it() {
    let (mut w, mind, captain, men) = march(Wish::Split);
    run(&mut w, 10);
    let aside = |w: &GameWorld, man| w.movement_goal(man).unwrap().y > at(30, 50).y;
    let gone = men.iter().filter(|&&man| aside(&w, man)).count();
    assert!(gone == 2 || gone == 3, "one company went aside: {gone}");
    arrives(&mut w, &mind, captain, &men);
}

#[test]
fn a_mind_that_gives_no_order_cannot_hold_the_march_open() {
    let (mut w, mind, captain, men) = march(Wish::Nothing);
    arrives(&mut w, &mind, captain, &men);
}

#[test]
fn sending_the_captain_aside_after_routing_does_not_finish_the_players_march() {
    let (mut w, mind, captain, men) = march(Wish::CaptainAside);
    for id in men {
        w.kill_unit(w.lookup[&id]);
    }
    arrives(&mut w, &mind, captain, &[captain]);
    assert!(mind.legs.lock().unwrap().len() > 1);
}
