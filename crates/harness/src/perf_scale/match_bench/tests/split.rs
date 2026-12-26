//! `match-bench --callgrind` splits a profile only when its call graph holds.
use super::counted::{cell, split_or_total};
use crate::perf_scale::callgrind::{Profile, parse};

/// Movement (own cost 10) calls the proposals (100); `searcher`, movement or
/// `free`, calls the route searches (`searches`).
fn profile(searcher: &str, searches: u64) -> Profile {
    let under = |name: &str| {
        if name == searcher {
            format!("cfn=<A as GameWorld>::serve_route_searches\ncalls=1 1\n1 {searches} 0 0 0\n")
        } else {
            String::new()
        }
    };
    let text = format!(
        "positions: line\nevents: Ir ILmr DLmr DLmw\n\
         fn=<A as GameWorld>::advance_movement\n1 10 0 0 0\n\
         cfn=<A as GameWorld>::propose_steps_into\ncalls=1 1\n1 100 0 0 0\n{}\
         fn=<A as GameWorld>::propose_steps_into\n1 100 0 0 0\n\
         fn=free\n1 5 0 0 0\n{}\
         fn=<A as GameWorld>::serve_route_searches\n1 {searches} 0 0 0\n\
         totals: {} 0 0 0\n",
        under("movement"),
        under("free"),
        115 + searches,
    );
    parse(&text).expect("profile")
}

#[test]
fn a_profile_with_its_call_graph_is_split() {
    let (stages, refused) = split_or_total(&profile("movement", 40), 1, 2).expect("split");
    assert_eq!(refused, None);
    assert_eq!(stages["route_search"]["ir"], 40);
    assert_eq!(stages["apply"]["ir"], 10);
    assert_eq!(stages["tick"]["per_tick"]["ir"], 77.5);
}

#[test]
fn searches_booked_on_another_function_leave_the_total_and_the_reason() {
    // 400 is more than movement holds; 4 would go unnoticed in the sums.
    for searches in [400, 4] {
        let (stages, refused) = split_or_total(&profile("free", searches), 1, 2).expect("total");
        let reason = refused.expect("not split");
        assert!(reason.contains("serve_route_searches"), "{reason}");
        assert_eq!(stages.len(), 1);
        assert_eq!(stages["tick"]["ir"], 115 + searches);
    }
}

#[test]
fn a_call_stack_lost_halfway_is_refused_too() {
    let mut halfway = profile("movement", 40);
    let search = "<A as GameWorld>::serve_route_searches".to_owned();
    halfway
        .edges
        .insert(("free".to_owned(), search), vec![4, 0, 0, 0]);
    let (stages, refused) = split_or_total(&halfway, 1, 2).expect("total");
    let reason = refused.expect("not split");
    assert!(reason.contains("not only from"), "{reason}");
    assert_eq!(stages.len(), 1);
}

#[test]
fn stages_that_do_not_add_up_are_still_refused() {
    let mut wrong = profile("movement", 40);
    for (name, cost) in &mut wrong.own {
        if name.ends_with("serve_route_searches") {
            cost[0] = 400;
        }
    }
    let (stages, refused) = split_or_total(&wrong, 1, 2).expect("total");
    let reason = refused.expect("not split");
    assert!(reason.contains("exceeds its parent"), "{reason}");
    assert_eq!(stages.len(), 1);
}

#[test]
fn a_profile_without_cache_events_is_an_error_not_a_report() {
    let mut wrong = profile("movement", 40);
    wrong.events.truncate(1);
    assert!(split_or_total(&wrong, 1, 2).is_err());
}

#[test]
fn the_table_shows_a_dash_for_what_was_not_split() {
    let (stages, _) = split_or_total(&profile("free", 4_000_000), 1, 2).expect("total");
    assert_eq!(cell(&stages, &["tick"]), "2");
    assert_eq!(cell(&stages, &["movement"]), "-");
    assert_eq!(cell(&stages, &["tick", "movement"]), "-");
    // A stage no function ran is 0 in a sum, not a gap.
    let (stages, _) = split_or_total(&profile("movement", 4_000_000), 1, 2).expect("split");
    assert_eq!(cell(&stages, &["route_search", "index_chunks"]), "2");
}
