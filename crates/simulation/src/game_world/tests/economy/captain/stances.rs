use super::*;
use crate::{CaptainMind, CaptainPlan, CaptainView, CompanyPosture, RecruitView};
use aoe_core::{CombatStance, Formation};
use std::sync::Arc;

fn army() -> (GameWorld, EntityId, Vec<(EntityId, CombatStance)>) {
    let (mut w, _) = setup();
    let members = (0..24)
        .map(|n| {
            let id = soldier(&mut w, UnitKind::Knight, 100 + n % 6, 100 + n / 6);
            let stance = [
                CombatStance::Aggressive,
                CombatStance::StandGround,
                CombatStance::Defensive,
                CombatStance::NoAttack,
            ][n as usize % 4];
            w.issue_stance(PlayerId(0), &[id], stance).unwrap();
            (id, stance)
        })
        .collect();
    let g = soldier(&mut w, UnitKind::Captain, 104, 104);
    (w, g, members)
}

fn restored(w: &GameWorld, members: &[(EntityId, CombatStance)]) {
    for &(id, stance) in members {
        assert_eq!(w.unit(id).unwrap().stance, stance, "soldier {id:?}");
    }
}

#[test]
fn even_a_badly_hurt_army_stands_and_fights() {
    let (mut w, g, members) = army();
    for id in members.iter().map(|m| m.0).chain([g]) {
        w.units[w.lookup[&id]].state.hp = 1;
    }
    w.spawn_kind(PlayerId(1), UnitKind::Knight, at(110, 104))
        .unwrap();
    decide(&mut w);
    assert_eq!(w.captain_status(g).unwrap().state, CaptainState::Fighting);
    restored(&w, &members);
    assert!(
        members
            .iter()
            .any(|&(id, _)| { w.movement_goal(id).is_some_and(|p| p.x > at(104, 104).x) })
    );
    let (loaded, report) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, world());
    assert_eq!(report.units_lost, 0, "{report:?}");
    restored(&loaded, &members);
}

/// Every company into a box and this stance, each second anew.
#[derive(Debug)]
struct Boxed(CombatStance);

impl CaptainMind for Boxed {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        let postures = view.companies.iter().map(|c| CompanyPosture {
            company: c.leader,
            formation: Some(Formation::Box),
            stance: Some(self.0),
        });
        CaptainPlan {
            postures: postures.collect(),
            ..Default::default()
        }
    }

    fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
        Vec::new()
    }
}

/// Twelve foot soldiers and their Captain.
fn company(w: &mut GameWorld) -> (Vec<EntityId>, EntityId) {
    let men = (0..12)
        .map(|n| soldier(w, UnitKind::Militia, 100 + n % 6, 100 + n / 6))
        .collect();
    (men, soldier(w, UnitKind::Captain, 103, 104))
}

#[test]
fn a_mind_gives_a_company_its_formation_and_stance_once() {
    let (mut w, _) = setup();
    let (men, _) = company(&mut w);
    // The player's own choice for one of them stands.
    w.issue_stance(PlayerId(0), &men[3..4], CombatStance::StandGround)
        .unwrap();
    w.set_captain_mind(PlayerId(0), Arc::new(Boxed(CombatStance::Defensive)));
    advance(&mut w, 11);
    for (n, &id) in men.iter().enumerate() {
        assert_eq!(w.formation(id), Some(Formation::Box));
        let wanted = [CombatStance::Defensive, CombatStance::StandGround][usize::from(n == 3)];
        assert_eq!(w.unit(id).unwrap().stance, wanted);
    }
    for _ in 0..20 {
        decide(&mut w);
        assert_eq!(w.captain_work().orders, 0);
    }
}

#[test]
fn a_stance_chosen_before_the_captain_came_stands() {
    let (mut w, _) = setup();
    w.set_captain_mind(PlayerId(0), Arc::new(Boxed(CombatStance::Defensive)));
    let men: Vec<_> = (0..4)
        .map(|n| soldier(&mut w, UnitKind::Militia, 100 + n, 100))
        .collect();
    w.issue_stance(PlayerId(0), &men[..1], CombatStance::StandGround)
        .unwrap();
    // Also when it is the one he had.
    w.issue_stance(PlayerId(0), &men[1..2], CombatStance::Aggressive)
        .unwrap();
    soldier(&mut w, UnitKind::Captain, 102, 103);
    advance(&mut w, 30);
    let stances: Vec<_> = men.iter().map(|&id| w.unit(id).unwrap().stance).collect();
    let (stand, attack) = (CombatStance::StandGround, CombatStance::Aggressive);
    let defend = CombatStance::Defensive;
    assert_eq!(stances, [stand, attack, defend, defend]);
}

#[test]
fn a_sheltered_soldier_keeps_the_stance_the_player_chose() {
    let (mut w, castle) = setup();
    let (men, _) = company(&mut w);
    w.issue_stance(PlayerId(0), &men[3..4], CombatStance::StandGround)
        .unwrap();
    w.set_captain_mind(PlayerId(0), Arc::new(Boxed(CombatStance::Defensive)));
    advance(&mut w, 11);
    for &id in &men[3..5] {
        w.issue_garrison(PlayerId(0), id, castle).unwrap();
    }
    for _ in 0..2_000 {
        w.advance();
        if men[3..5].iter().all(|&id| w.unit(id).is_none()) {
            break;
        }
    }
    // The mind speaks to a company of which two are not on the map.
    advance(&mut w, 30);
    for &id in &men[3..5] {
        assert!(w.unit(id).is_none() && w.captain_of(id).is_some());
    }
    w.issue_ungarrison(PlayerId(0), castle, None).unwrap();
    w.set_captain_mind(PlayerId(0), Arc::new(Boxed(CombatStance::NoAttack)));
    advance(&mut w, 1_500);
    let stances = [3, 4].map(|n| w.unit(men[n]).unwrap().stance);
    assert_eq!(stances, [CombatStance::StandGround, CombatStance::NoAttack]);
}

/// Marches everybody in a box, and wants the archers staggered once they are on their way.
#[derive(Debug)]
struct Changing;

const CHANGE: u64 = 40;

impl CaptainMind for Changing {
    fn command(&self, view: &CaptainView) -> CaptainPlan {
        let postures = view.companies.iter().map(|c| {
            let changed = c.kind == crate::CompanyKind::Archers && view.tick >= CHANGE;
            CompanyPosture {
                company: c.leader,
                formation: Some(if changed {
                    Formation::Staggered
                } else {
                    Formation::Box
                }),
                stance: None,
            }
        });
        CaptainPlan {
            postures: postures.collect(),
            march: Some(crate::ArmyMarch {
                to: at(130, 101),
                engineer: false,
            }),
            ..Default::default()
        }
    }

    fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
        Vec::new()
    }
}

#[test]
fn a_march_keeps_the_formation_it_began_with() {
    let (mut w, _) = setup();
    let [foot, archers] = [(UnitKind::Militia, 100), (UnitKind::Archer, 101)].map(|(kind, y)| {
        let men = (0..6).map(|n| soldier(&mut w, kind, 100 + n, y));
        men.collect::<Vec<_>>()
    });
    soldier(&mut w, UnitKind::Captain, 103, 104);
    w.set_captain_mind(PlayerId(0), Arc::new(Changing));
    advance(&mut w, 80);
    for &id in foot.iter().chain(&archers) {
        assert_eq!(w.formation(id), Some(Formation::Box));
        assert!(w.unit(id).unwrap().position.x < at(125, 101).x);
    }
    advance(&mut w, 600);
    for (men, form) in [(&foot, Formation::Box), (&archers, Formation::Staggered)] {
        for &id in men {
            assert_eq!(w.formation(id), Some(form));
            assert!(w.unit(id).unwrap().position.x > at(122, 101).x);
        }
    }
}

#[test]
fn nobody_leaves_a_fight_to_line_up() {
    let (mut w, _) = setup();
    let (men, _) = company(&mut w);
    let foe = w
        .spawn_kind(PlayerId(1), UnitKind::Knight, at(102, 98))
        .unwrap();
    w.units[w.lookup[&foe]].state.max_hp = 5_000;
    w.units[w.lookup[&foe]].state.hp = 5_000;
    advance(&mut w, 60);
    let fighters = |w: &GameWorld| -> Vec<_> {
        let fights = |id: &&EntityId| w.unit(**id).is_some_and(|u| u.attack_target == Some(foe));
        men.iter().filter(fights).copied().collect()
    };
    let before = fighters(&w);
    assert!(!before.is_empty());
    let hurt = w.unit(foe).unwrap().hp;
    w.set_captain_mind(PlayerId(0), Arc::new(Boxed(CombatStance::Defensive)));
    advance(&mut w, 60);
    // Some may have fallen.
    assert!(fighters(&w).len() * 2 > before.len());
    assert!(w.unit(foe).unwrap().hp < hurt);
    w.kill_unit(w.lookup[&foe]);
    // Everybody walks back to where he was called away from. At the first decision after the
    // last one has arrived, all of them line up: a mind is asked every ten ticks.
    let back = |w: &GameWorld| {
        let busy = |u: crate::GameUnit| {
            u.moving || u.attack_target.is_some() || w.combat.resuming.contains_key(&u.id)
        };
        !men.iter().filter_map(|&id| w.unit(id)).any(busy)
    };
    for tick in 0.. {
        assert!(tick < 1_000, "somebody never came back");
        if back(&w) {
            break;
        }
        w.advance();
    }
    advance(&mut w, 10);
    for &id in men
        .iter()
        .filter(|id| w.unit(**id).is_some_and(|u| u.hp > 0))
    {
        assert_eq!(w.formation(id), Some(Formation::Box));
    }
}
