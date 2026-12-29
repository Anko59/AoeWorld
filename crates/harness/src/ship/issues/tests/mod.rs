use super::*;
use std::sync::Mutex;

pub(in crate::ship) static ENVIRONMENT: Mutex<()> = Mutex::new(());

fn item(number: u64, title: &str, labels: &[&str]) -> Issue {
    Issue {
        number,
        title: title.into(),
        fingerprint_marker: None,
        labels: labels
            .iter()
            .map(|name| Label {
                name: (*name).into(),
            })
            .collect(),
        url: format!("https://github.com/o/r/issues/{number}"),
    }
}

#[test]
fn issue_text_limits_count_characters_and_allow_only_newline_and_tab_controls() {
    assert!(validate_text("title", &"x".repeat(TITLE_LIMIT), TITLE_LIMIT).is_ok());
    assert!(validate_text("title", &"x".repeat(TITLE_LIMIT + 1), TITLE_LIMIT).is_err());
    assert!(validate_text("body", &"x".repeat(BODY_LIMIT), BODY_LIMIT).is_ok());
    assert!(validate_text("body", &"x".repeat(BODY_LIMIT + 1), BODY_LIMIT).is_err());
    assert!(validate_text("body", "line\n\tindented", BODY_LIMIT).is_ok());
    for control in ['\0', '\r', '\u{7f}', '\u{1b}'] {
        assert!(validate_text("body", &format!("a{control}b"), BODY_LIMIT).is_err());
    }
    assert!(marked_body(&"x".repeat(BODY_LIMIT), "title").is_err());
}

#[test]
fn priorities_are_unique_and_experiments_can_have_an_area() {
    assert_eq!(
        parse_issue_input("Measure\nlabels: next, area:ci, experiment, next\n\nHow fast?")
            .unwrap()
            .1,
        ["next", "area:ci", "experiment"]
    );
    assert!(parse_issue_input("Fix\n\nDetails").unwrap().1.is_empty());
    assert_eq!(
        parse_issue_input("Flaky map\nlabels: next, area:e2e\n\nDetails")
            .unwrap()
            .1,
        ["next", "area:e2e"]
    );
    for invalid in [
        "now, later",
        "area:",
        "area:bad_name",
        "priority:high",
        "blocked",
    ] {
        assert!(labels_from(invalid).is_err());
    }
}

#[test]
fn next_orders_by_priority_then_oldest_and_includes_unlabelled() {
    let mut issues = [
        item(1, "a", &[]),
        item(3, "c", &["later"]),
        item(5, "e", &["experiment", "now"]),
        item(4, "d", &["next"]),
        item(2, "b", &["now"]),
    ];
    issues.sort_by_key(rank);
    assert_eq!(issues.map(|issue| issue.number), [2, 5, 4, 3, 1]);
}

#[test]
fn only_matching_title_fingerprint_marker_deduplicates() {
    let title = "Repair queue ordering";
    let mut decoy = item(9, "A different task", &["area:harness"]);
    assert_eq!(duplicate_index(&[decoy.clone()], title), None);
    decoy.title = title.into();
    assert_eq!(duplicate_index(&[decoy.clone()], title), None);
    decoy.fingerprint_marker = Some(fingerprint(title));
    assert_eq!(duplicate_index(&[decoy.clone()], title), Some(0));
    decoy.labels.clear();
    assert_eq!(duplicate_index(&[decoy], title), Some(0));
}

#[test]
fn last_marker_wins_after_malformed_or_copied_markers() {
    let title = "Follow up task";
    let digest = fingerprint(title);
    let copied = fingerprint("Source task");
    for earlier in ["not-a-digest".to_owned(), copied] {
        let body = format!("quoted marker: {MARKER}{earlier} -->\n\n{MARKER}{digest} -->");
        assert_eq!(fingerprint_marker(&body).as_deref(), Some(digest.as_str()));
    }
}

#[test]
fn issue_input_refuses_reserved_marker_prefixes_in_title_or_body() {
    assert!(contains_marker_prefix("<!-- AOE-FINGERPRINT : copied -->"));
    assert!(contains_marker_prefix("<!-- aoe- fingerprint: copied -->"));
    assert!(!contains_marker_prefix("ordinary body text"));

    let _guard = ENVIRONMENT.lock().unwrap();
    let previous = std::env::var_os("AOE_AGENT_ROLE");
    unsafe { std::env::set_var("AOE_AGENT_ROLE", "main") };
    assert!(
        issue_with_input(
            Path::new("."),
            std::io::Cursor::new(b"Task\n\n<!-- aoe-fingerprint: copied-marker -->\n")
        )
        .is_err()
    );
    assert!(
        issue_with_input(
            Path::new("."),
            std::io::Cursor::new(b"<!-- aoe-fingerprint: copied --> title\n\nbody")
        )
        .is_err()
    );
    restore("AOE_AGENT_ROLE", previous);
}

#[test]
fn pagination_keeps_all_issues_and_fails_above_the_safety_cap() {
    let many: Vec<_> = (1..=501)
        .map(|number| {
            serde_json::json!({
                "number": number, "title": format!("task {number}"), "body": "", "labels": [],
                "createdAt": format!("2026-01-{number:02}"), "url": "url"
            })
        })
        .collect();
    let parsed = parse_issue_pages(serde_json::json!(many).to_string().as_bytes()).unwrap();
    assert_eq!(parsed.len(), 501);
    assert_eq!(parsed[0].number, 1);
    let over_cap: Vec<_> = (0..=ISSUE_CAP)
        .map(|number| {
            serde_json::json!({
                "number": number, "title": "x", "body": "", "labels": [], "created_at": "", "url": ""
            })
        })
        .collect();
    let error = parse_issue_pages(serde_json::json!(over_cap).to_string().as_bytes()).unwrap_err();
    assert!(error.to_string().contains("more than 10000"));
}

#[test]
fn rust_issue_commands_refuse_unknown_agent_roles() {
    let _guard = ENVIRONMENT.lock().unwrap();
    let previous = std::env::var_os("AOE_AGENT_ROLE");
    unsafe { std::env::set_var("AOE_AGENT_ROLE", "general-purpose") };
    assert!(issue_with_input(Path::new("."), std::io::Cursor::new(b"body")).is_err());
    assert!(next(Path::new(".")).is_err());
    restore("AOE_AGENT_ROLE", previous);
}

fn restore(name: &str, value: Option<std::ffi::OsString>) {
    match value {
        Some(value) => unsafe { std::env::set_var(name, value) },
        None => unsafe { std::env::remove_var(name) },
    }
}

mod transport;
