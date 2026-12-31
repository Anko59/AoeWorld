use super::*;
use aoe_core::GeneralOrder;
use std::sync::Arc;

/// One vanguard goes first. Other Captains lend their Engineers.
#[derive(Debug)]
struct Vanguard;

impl crate::GeneralMind for Vanguard {
    fn command(&self, view: &crate::GeneralView) -> crate::GeneralPlan {
        let mut plan = crate::TodaysGeneral.command(view);
        plan.orders
            .retain(|d| d.captain == view.captains[0].army.captain);
        plan.follow = None;
        plan
    }
}

#[test]
fn general_pools_engineers_on_one_bridge_without_taking_a_players_builder() {
    let (mut w, first, troops) = army(river_width(true, 30..34), 1);
    let mut captains = vec![first];
    for y in [21, 24] {
        w.spawn_kind(ME, UnitKind::Engineer, at(17, y)).unwrap();
        captains.push(w.spawn_kind(ME, UnitKind::Captain, at(16, y)).unwrap());
    }
    let g = w.spawn_kind(ME, UnitKind::General, at(16, 18)).unwrap();
    let crew: Vec<_> = captains
        .iter()
        .map(|&captain| {
            w.player_units(ME)
                .find(|u| {
                    u.kind == UnitKind::Engineer && w.captain_controller(u.id) == Some(captain)
                })
                .unwrap()
                .id
        })
        .collect();
    // A completed walk returns an Engineer to his Captain. Keep the
    // player's order in flight while the vanguard reaches the river.
    w.issue_move(crew[2], at(14, 58)).unwrap();
    w.captain_player_order(ME, &[crew[2]], None);
    w.set_general_mind(ME, Arc::new(Vanguard));
    w.issue_general_order(ME, g, GeneralOrder::Move(at(48, 20)))
        .unwrap();
    assert!(until(&mut w, 60, |w| {
        let jobs = &w.economy.builders;
        jobs.get(&crew[0])
            .is_some_and(|a| jobs.get(&crew[1]).is_some_and(|b| a.building == b.building))
    }));
    assert!(!w.economy.builders.contains_key(&crew[2]));
    assert_eq!(w.captain_controller(crew[1]), Some(captains[1]));
    assert_eq!(w.captain_controller(crew[2]), None);
    assert!(until(&mut w, 180, |w| across(w, &troops, 40) == 6));
    assert_eq!(bridges(&w), 1);
}
