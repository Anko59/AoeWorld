//! A mind may answer anything. What cannot be done is left out, and the game goes on.
use super::*;
use crate::{
    ArmyDispatch, ArmyMarch, CaptainActor, CaptainMind, CaptainOrder, CaptainPlan, CaptainView,
    CompanyPosture, GeneralMind, GeneralPlan, GeneralView, RecruitView,
};
use aoe_core::{CombatStance, Formation, GeneralOrder};
use std::sync::Arc;

const ME: PlayerId = PlayerId(0);
const NOBODY: EntityId = EntityId(987_654);

/// Places beyond each edge of the map, and as far as a number goes.
fn outside() -> [WorldPosition; 5] {
    let edge = 2_000 * 1024;
    [
        (-1, 9_000),
        (9_000, -1),
        (edge, edge),
        (i32::MAX, 0),
        (0, i32::MIN),
    ]
    .map(|(x, y)| WorldPosition::new(x, y))
}

#[derive(Debug)]
struct Nonsense {
    dead: EntityId,
}

impl CaptainMind for Nonsense {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        let known = view.companies.iter().map(|c| c.leader);
        let named: Vec<_> = known.chain([self.dead, NOBODY, view.captain.id]).collect();
        let who = named.iter().map(|&id| CaptainActor::Company(id));
        let who: Vec<_> = who.chain([CaptainActor::Captain]).collect();
        // Each several times over.
        let orders = (0..40).flat_map(|i| {
            who.iter().map(move |&who| CaptainOrder {
                who,
                to: outside()[i % 5],
                attack_move: i % 2 == 0,
            })
        });
        CaptainPlan {
            state: None,
            march: Some(ArmyMarch {
                to: outside()[(view.tick / 10 % 5) as usize],
                engineer: true,
            }),
            split: named.repeat(40),
            postures: [self.dead, NOBODY, view.captain.id]
                .map(|company| CompanyPosture {
                    company,
                    formation: Some(Formation::Box),
                    stance: Some(CombatStance::NoAttack),
                })
                .repeat(40),
            orders: orders.collect(),
        }
    }

    fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
        [UnitKind::General, UnitKind::Villager, UnitKind::Trebuchet].repeat(40)
    }

    fn watches_march(&self) -> bool {
        true
    }
}

impl GeneralMind for Nonsense {
    fn command(&self, view: &GeneralView) -> GeneralPlan {
        let mut plan = GeneralPlan::default();
        let captains = view.captains.iter().map(|a| a.army.captain);
        for captain in captains.chain([self.dead, NOBODY, view.general]) {
            plan.orders
                .extend(outside().map(|destination| ArmyDispatch {
                    captain,
                    destination,
                }));
        }
        plan.follow = Some(outside()[0]);
        plan.assist = Some(NOBODY);
        plan.build_barracks = true;
        plan
    }
}

#[test]
fn orders_outside_the_map_and_for_nobody_change_nothing() {
    let (mut w, _) = setup();
    let men: Vec<_> = (0..12)
        .map(|i| soldier(&mut w, UnitKind::Militia, 100 + i % 6, 100 + i / 6))
        .collect();
    let captain = soldier(&mut w, UnitKind::Captain, 103, 103);
    w.kill_unit(w.lookup[&men[0]]);
    let mind = Arc::new(Nonsense { dead: men[0] });
    w.set_captain_mind(ME, mind.clone());
    w.issue_captain_training(ME, captain, true).unwrap();
    let places = |w: &GameWorld| -> Vec<_> {
        let ids = men[1..].iter().chain([&captain]);
        ids.map(|&id| w.unit(id).unwrap().position.tile_floor())
            .collect()
    };
    let before = places(&w);
    advance(&mut w, 60);
    assert_eq!(places(&w), before);
    for id in &men[1..] {
        assert_eq!(w.unit(*id).unwrap().stance, CombatStance::Aggressive);
        assert_ne!(w.formation(*id), Some(Formation::Box));
    }

    let general = soldier(&mut w, UnitKind::General, 103, 105);
    w.set_general_mind(ME, mind);
    w.issue_general_order(ME, general, GeneralOrder::Move(at(140, 100)))
        .unwrap();
    advance(&mut w, 60);
    assert_eq!(w.counters()["general_dispatches"], 0);
    assert_eq!(places(&w), before);

    // The player's own march still gets there: a mind that never serves it is passed over.
    w.issue_captain_pacify(ME, captain, at(120, 100)).unwrap();
    advance(&mut w, 1_500);
    assert!(places(&w).iter().all(|tile| tile.x > 110));
}
