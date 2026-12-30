//! What another mind ordered company by company, against recruits, the player and a save.
use super::*;
use crate::{CaptainActor, CaptainMind, CaptainOrder, CaptainPlan, CaptainView, RecruitView};
use aoe_core::{Formation, Seed, WorldConfig};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Sends each company and the Captain on their own: along the player's march, else to `post`.
#[derive(Debug)]
struct OneByOne {
    post: WorldPosition,
    attack: AtomicBool,
}

impl CaptainMind for OneByOne {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        let to = view.leg.unwrap_or(self.post);
        let attack_move = self.attack.load(Ordering::Relaxed);
        let actors = view
            .companies
            .iter()
            .map(|c| CaptainActor::Company(c.leader))
            .chain([CaptainActor::Captain]);
        CaptainPlan {
            orders: actors
                .map(|who| CaptainOrder {
                    who,
                    to,
                    attack_move,
                })
                .collect(),
            ..Default::default()
        }
    }

    fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
        Vec::new()
    }
}

struct Field {
    w: GameWorld,
    mind: Arc<OneByOne>,
    captain: EntityId,
    men: Vec<EntityId>,
}

fn open() -> GameWorld {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    w.set_fog_disabled(true);
    w
}

/// Three militia and two archers at the left, their post ten tiles to the right.
fn field() -> Field {
    let mut w = open();
    let mind = Arc::new(OneByOne {
        post: at(40, 30),
        attack: AtomicBool::new(false),
    });
    w.set_captain_mind(PlayerId(0), mind.clone());
    let mut men: Vec<_> = (0..3)
        .map(|i| soldier(&mut w, UnitKind::Militia, 30, 28 + 2 * i))
        .collect();
    men.extend((0..2).map(|i| soldier(&mut w, UnitKind::Archer, 28, 28 + 2 * i)));
    let captain = soldier(&mut w, UnitKind::Captain, 26, 30);
    Field {
        w,
        mind,
        captain,
        men,
    }
}

fn run(w: &mut GameWorld, seconds: u32) {
    for _ in 0..seconds * w.config().tick_hz {
        w.advance();
    }
}

/// Whether the Captain's own order and each company's still stand.
fn standing(f: &Field) -> Vec<bool> {
    let army = &f.w.economy.captains.armies[&f.captain];
    std::iter::once(army.order.is_some())
        .chain(army.companies.iter().map(|c| c.order.is_some()))
        .collect()
}

fn join(f: &mut Field, x: i32, y: i32) -> EntityId {
    let id = soldier(&mut f.w, UnitKind::Militia, x, y);
    let unit = f.w.unit(id).unwrap();
    f.w.claim_captain_unit(f.captain, unit);
    assert_eq!(f.w.captain_controller(id), Some(f.captain));
    id
}

#[test]
fn a_repeated_company_order_sends_only_the_straggler() {
    let mut f = field();
    run(&mut f.w, 20);
    decide(&mut f.w);
    assert_eq!(f.w.captain_work().orders, 0, "everybody is at the post");
    let late = join(&mut f, 80, 30);
    decide(&mut f.w);
    assert_eq!(f.w.captain_work().orders, 1);
    assert!(f.w.movement_goal(late).is_some());
    assert!(f.men.iter().all(|&man| f.w.movement_goal(man).is_none()));
}

#[test]
fn a_players_march_ends_though_a_recruit_joins_at_its_end() {
    let mut f = field();
    f.w.issue_captain_pacify(PlayerId(0), f.captain, at(60, 30))
        .unwrap();
    run(&mut f.w, 2);
    // Close enough to the goal that no order is due to him.
    join(&mut f, 60, 34);
    run(&mut f.w, 70);
    assert_eq!(f.w.economy.captains.armies[&f.captain].owner_march, None);
}

#[test]
fn a_players_march_ends_while_a_whole_company_is_on_his_own_orders() {
    let mut f = field();
    f.w.issue_player_formation_move(
        PlayerId(0),
        &f.men[3..],
        Formation::Line,
        at(30, 120),
        false,
        false,
    )
    .unwrap();
    f.w.issue_captain_pacify(PlayerId(0), f.captain, at(40, 30))
        .unwrap();
    run(&mut f.w, 30);
    assert!(f.w.movement_goal(f.men[3]).is_some(), "still on his way");
    assert_eq!(f.w.economy.captains.armies[&f.captain].owner_march, None);
}

#[test]
fn stop_hold_and_a_new_march_end_a_standing_order() {
    let mut f = field();
    decide(&mut f.w);
    assert_eq!(standing(&f), [true; 3]);
    f.w.issue_stop(PlayerId(0), f.captain).unwrap();
    assert_eq!(standing(&f), [false; 3]);
    decide(&mut f.w);
    assert_eq!(standing(&f), [true; 3]);
    assert!(
        f.men.iter().all(|&man| f.w.movement_goal(man).is_some()),
        "the whole company is ordered again"
    );
    f.w.issue_captain_move(PlayerId(0), f.captain, at(30, 60))
        .unwrap();
    assert_eq!(standing(&f), [false; 3]);
    f.w.issue_stop(PlayerId(0), f.captain).unwrap();
    decide(&mut f.w);
    assert_eq!(standing(&f), [true; 3]);
    f.w.issue_captain_pacify(PlayerId(0), f.captain, at(60, 60))
        .unwrap();
    assert_eq!(standing(&f), [false; 3]);
}

#[test]
fn an_attack_move_to_the_same_spot_is_a_new_order() {
    let mut f = field();
    run(&mut f.w, 20);
    f.mind.attack.store(true, Ordering::Relaxed);
    decide(&mut f.w);
    assert_eq!(f.w.captain_work().orders, 3);
    let army = &f.w.economy.captains.armies[&f.captain];
    assert_eq!(army.order.map(|o| o.1), Some(true));
}

#[test]
fn a_standing_order_is_given_again_after_loading() {
    let mut f = field();
    decide(&mut f.w);
    let (mut loaded, _) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&f.w, open());
    loaded.set_captain_mind(PlayerId(0), f.mind.clone());
    f.w = loaded;
    assert_eq!(standing(&f), [false; 3]);
    decide(&mut f.w);
    assert_eq!(standing(&f), [true; 3]);
}
