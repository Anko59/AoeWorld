use super::super::{roadmap, tree::Issue};

fn issue(number: u64, kind: &str, parent: Option<u64>, status: &str, title: &str) -> Issue {
    Issue {
        number,
        title: title.into(),
        kind: kind.into(),
        parent,
        status: status.into(),
        ..Default::default()
    }
}

#[test]
fn goals_list_open_stories_most_advanced_first_with_counts_and_measure() {
    let mut goal = issue(1, "Goal", None, "", "Real time on the owner's games");
    goal.fields.insert("Metric".into(), "10 ticks/s".into());
    goal.fields.insert("Priority".into(), "P0".into());
    let mut later = issue(2, "Goal", None, "", "Maps");
    later.fields.insert("Priority".into(), "P2".into());
    let mut flight = issue(12, "Story", Some(1), "In progress", "Office mode");
    flight.fields.insert("Area".into(), "scale".into());
    flight.children = (3, 1);
    let issues = [
        goal,
        later,
        issue(11, "Story", Some(1), "Backlog", "Rung 2"),
        flight,
        issue(13, "Story", Some(1), "Todo", "Rung 1"),
        issue(14, "Task", Some(12), "Todo", "a task"),
        issue(20, "Story", Some(2), "Todo", "Rivers"),
        issue(30, "", None, "", "loose bug"),
    ];
    let text = roadmap::report(&issues);
    let expected = "\
## #1 Real time on the owner's games (1 In progress, 1 Todo, 1 Backlog)
   measure: 10 ticks/s
   #12 In progress Office mode (scale) [1/3]
   #13 Todo        Rung 1
   #11 Backlog     Rung 2

## #2 Maps (1 Todo)
   #20 Todo        Rivers

2 goals, 8 open issues, 1 outside the tree (make next still ranks them)
";
    assert_eq!(text, expected);
}
