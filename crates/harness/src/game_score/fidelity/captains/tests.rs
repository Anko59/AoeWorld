use super::*;
use aoe_core::{Seed, WorldConfig};
use aoe_simulation::{GameWorld, UnitKind};
use trial::{Grade, ResultRow};

#[test]
fn paired_draws_keep_ground_and_chance_and_swap_only_the_minds() {
    let [a, b] = pair(Kind::Unequal, 2, 1, [Today, Nearest]);
    assert_eq!((a.field, a.seed), (b.field, b.seed));
    assert_ne!(a.minds, b.minds);
    assert_eq!(a.minds, report::oriented(b.minds, b.swapped));
    assert_ne!(pair(a.kind, a.field, 2, a.minds)[0].seed, a.seed);
}

#[test]
fn every_candidate_meets_todays_mind_and_every_other() {
    let added = pairs(3).split_off(pairs(0).len());
    let [a, b, c] = [0, 1, 2].map(Mind::Candidate);
    let expected = [[Today, a], [a, b], [a, c], [Today, b], [b, c], [Today, c]];
    assert_eq!(added, expected);
}

#[test]
fn expensive_leaders_and_partial_damage() {
    let price = ground::price(UnitKind::Captain).unwrap();
    assert_eq!(trial::damage(0, 100, price), 1600.);
    assert_eq!(trial::damage(75, 100, price), 400.);
    assert_eq!(trial::damage(101, 100, price), 0.);
}

#[test]
fn ten_unanimous_fields_and_not_nine_or_eight_to_two() {
    let threshold = 0.05 / 18.;
    assert!(report::sign_p(10, 0) < threshold);
    assert!(report::sign_p(9, 0) > threshold);
    assert!(report::sign_p(8, 2) > threshold);
    assert_eq!(report::sign_p(0, 0), 1.);
}

fn plain() -> GameWorld {
    GameWorld::new(WorldConfig::new(48, 24, Seed(2)).unwrap()).unwrap()
}

#[test]
fn controls_keep_the_same_units_but_only_today_has_a_commander() {
    for mind in [Today, Still, Nearest] {
        let mut world = plain();
        let job = pair(Kind::Open, 0, 0, [mind, Today])[0];
        let army = trial::deploy(&mut world, job, 0, &[UnitKind::Archer; 8]).unwrap();
        assert_eq!(world.units().count(), 9);
        assert_eq!(
            world.captain_controller(army.ids[0]),
            (mind == Today).then_some(army.leader)
        );
    }
}

#[test]
fn the_idle_army_cannot_win_a_march() {
    for mind in [Today, Nearest] {
        let job = pair(Kind::Transit, 0, 0, [mind, Still])[0];
        let mut row = ResultRow {
            job,
            grades: [Grade::default(); 2],
            hz: 0,
            soldier_ticks: 0,
            cpu_ns: 0,
        };
        for side in 0..2 {
            trial::fight(plain(), &[UnitKind::Militia; 8], &[side], &mut row, false).unwrap();
        }
        assert_eq!(row.hz, 10);
        assert!(row.grades[0].t90.is_some());
        assert_eq!(row.grades[1].arrival, 0.);
        assert!(!row.grades[1].goal);
        assert_eq!(row.grades[1].t90, None);
        assert!(row.grades.iter().all(|g| g.spent > 0));
    }
}

#[test]
fn the_contest_counts_control_code_without_changing_the_regular_profile() {
    let mut costs = crate::game_score::profile::Costs::default();
    costs.add("positions: line\nfl=/w/crates/harness/src/game_score/fidelity/captains/controls.rs\nfn=aoe_harness::controls\n1 10\nfl=/w/crates/simulation/src/game_world/economy/captain/orders.rs\nfn=aoe_simulation::captain\n1 20\n");
    assert_eq!(costs.contest().unwrap().phases["mind"], 30);
    assert_eq!(costs.profile().unwrap().phases["offices"], 20);
}

#[test]
fn a_moving_opponent_can_take_the_field_while_the_stationary_side_cannot() {
    let roster = [
        UnitKind::Militia,
        UnitKind::Archer,
        UnitKind::Knight,
        UnitKind::Spearman,
    ]
    .repeat(3);
    for job in pair(Kind::Open, 0, 1, [Nearest, Still]) {
        let mut row = ResultRow {
            job,
            grades: [Grade::default(); 2],
            hz: 0,
            soldier_ticks: 0,
            cpu_ns: 0,
        };
        trial::fight(plain(), &roster, &[0, 1], &mut row, false).unwrap();
        let [moving, idle] = report::oriented(row.grades, job.swapped);
        assert!(moving.t90.is_some() || moving.goal || moving.destroyed > 0.);
        assert!(!idle.goal);
        assert_eq!(idle.arrival, 0.);
        assert!(row.soldier_ticks > 0);
    }
}

#[test]
fn the_report_scores_fields_and_preserves_a_physical_seat_advantage() {
    let mut rows = Vec::new();
    for kind in KINDS {
        for field in 0..2 {
            for draw in 0..3 {
                for minds in pairs(0) {
                    for job in pair(kind, field, draw, minds) {
                        let mut grades = [Grade::default(); 2];
                        if minds[0] == minds[1] {
                            grades[0].goal = true;
                        } else if kind == Kind::Passage {
                            grades[usize::from(job.swapped)].goal = true;
                        }
                        rows.push(ResultRow {
                            job,
                            grades,
                            hz: 10,
                            soldier_ticks: 1,
                            cpu_ns: 1,
                        });
                    }
                }
            }
        }
    }
    let mut table = String::new();
    report::grades(&rows, &mut table).unwrap();
    assert!(table.contains("100.0% left and 0.0% right"));
    assert!(table.contains("fields 2 won, 0 lost, 0 tied"));
    assert!(table.contains("Passage at -100.0 goal pp"));
    rows[1].grades[0].goal = false;
    assert!(report::grades(&rows, &mut String::new()).is_err());
}
