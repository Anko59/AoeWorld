use super::*;
use std::{fs, os::unix::fs::PermissionsExt, process::Command, sync::Mutex};

pub(in crate::ship) static ENVIRONMENT: Mutex<()> = Mutex::new(());

fn item(number: u64, title: &str, labels: &[&str]) -> Issue {
    Issue {
        number,
        title: title.into(),
        fingerprint_marker: None,
        flaky: None,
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
fn issue_labels_are_limited_to_blocked_because_priority_and_area_are_fields() {
    assert!(allowed_label("blocked"));
    for label in [
        "priority:high",
        "priority:medium",
        "area:harness",
        "bug",
        "review-follow-up",
        "area:",
    ] {
        assert!(!allowed_label(label), "{label}");
    }
    assert_eq!(labels_from("blocked").unwrap(), ["agent-found", "blocked"]);
    assert!(labels_from("priority:high").is_err());
    assert_eq!(
        parse_issue_input("Task title\nlabels: blocked\n\nDetails").unwrap(),
        (
            "Task title".to_owned(),
            vec!["agent-found".to_owned(), "blocked".to_owned()],
            "Details".to_owned()
        )
    );
    assert!(parse_issue_input("Task title\n\nDetails").is_ok());
    assert!(parse_issue_input("Task title\nlabels: area:bad_name\n\nDetails").is_err());
}

#[test]
fn only_matching_title_fingerprint_marker_and_agent_label_deduplicates() {
    let title = "Repair queue ordering";
    let mut decoy = item(9, "A different task", &[AGENT_LABEL]);
    assert_eq!(duplicate_index(&[decoy.clone()], title), None);
    decoy.title = title.into();
    assert_eq!(duplicate_index(&[decoy.clone()], title), None);
    decoy.fingerprint_marker = Some(fingerprint(title));
    assert_eq!(duplicate_index(&[decoy.clone()], title), Some(0));
    decoy.labels.clear();
    assert_eq!(duplicate_index(&[decoy], title), None);
}

#[test]
fn github_api_issue_url_is_not_used_when_browser_url_is_available() {
    let page = serde_json::json!([{
        "number": 12,
        "title": "Browser URL",
        "url": "https://api.github.com/repos/o/r/issues/12",
        "html_url": "https://github.com/o/r/issues/12"
    }]);
    let parsed = parse_issue_pages(page.to_string().as_bytes()).unwrap();
    assert_eq!(parsed[0].url, "https://github.com/o/r/issues/12");
}

#[test]
fn issue_page_retains_only_the_duplicate_marker_not_the_response_body() {
    let title = "Retain marker only";
    let marker = format!("{MARKER}{} -->", fingerprint(title));
    let page = serde_json::json!([{
        "number": 12,
        "title": title,
        "body": format!("large response body\n\n{MARKER}not-a-digest -->\n{marker}"),
        "labels": [{"name": AGENT_LABEL}],
        "url": "https://api.github.com/repos/o/r/issues/12",
        "html_url": "https://github.com/o/r/issues/12"
    }]);
    let parsed = parse_issue_pages(page.to_string().as_bytes()).unwrap();
    assert_eq!(
        parsed[0].fingerprint_marker.as_deref(),
        Some(fingerprint(title).as_str())
    );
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
fn null_and_missing_issue_bodies_parse_as_empty() {
    let page = serde_json::json!([
        {"number": 12, "title": "Null body", "body": null},
        {"number": 13, "title": "Missing body"}
    ]);
    let parsed = parse_issue_pages(page.to_string().as_bytes()).unwrap();
    assert_eq!(
        parsed.iter().map(|issue| issue.number).collect::<Vec<_>>(),
        [12, 13]
    );
    assert!(
        parsed
            .iter()
            .all(|issue| issue.fingerprint_marker.is_none())
    );
}

#[test]
fn issue_and_next_hook_routes_select_the_issue_module_probe() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let launcher = fs::read_to_string(root.join(".agents/hooks/harness.sh")).unwrap();
    assert!(launcher.contains("issue|next) probe=crates/harness/src/ship/issues.rs"));
}

/// What the stubbed GraphQL answers: the types, the Area field, and a Goal as parent.
const GRAPHQL: &str = r#"{"data":{"repository":{"id":"R","issueTypes":{"nodes":[{"id":"T","name":"Task"},{"id":"B","name":"Bug"}]},"issueFields":{"nodes":[{"id":"F","name":"Area","options":[{"id":"O","name":"harness"}]}]},"planningStatuses":{"nodes":[{"id":"S","name":"Backlog"}]},"issue":{"id":"I","status":null},"parent":{"id":"P","issueType":{"name":"Goal"}}}}}"#;

#[test]
fn an_issue_without_a_parent_or_a_known_area_goal_is_refused_and_a_goal_needs_none() {
    let config: Config = serde_json::from_str(
        r#"{"game_review":1,"other_review":2,"nightly":3,"dev_ci":4,"goals":{"harness":5}}"#,
    )
    .unwrap();
    let placed = |text: &str| in_tree(&config, crate::planning::link::split(text).unwrap().1);
    let task = placed("t\narea: harness\n\nb").unwrap();
    assert_eq!((task.kind.as_deref(), task.parent), (Some("Task"), Some(5)));
    assert_eq!(
        placed("t\ntype: Bug\nparent: #9\n\nb").unwrap().parent,
        Some(9)
    );
    assert_eq!(placed("t\ntype: Goal\n\nb").unwrap().parent, None);
    assert!(placed("t\n\nb").is_err());
    assert!(placed("t\narea: combat\n\nb").is_err());
}

#[test]
fn make_issue_uses_origin_ignores_repo_override_and_does_not_match_marker_decoy() {
    let _guard = ENVIRONMENT.lock().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("checkout");
    fs::create_dir_all(&root).unwrap();
    Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    Command::new("git")
        .args([
            "remote",
            "add",
            "origin",
            "https://github.com/project/checkout.git",
        ])
        .current_dir(&root)
        .status()
        .unwrap();
    let bin = temp.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let log = temp.path().join("gh-args.log");
    let gh = bin.join("gh");
    fs::write(&gh, "#!/bin/sh\nprintf 'GH_HOST=<%s> GH_REPO=<%s>\\n' \"${GH_HOST-unset}\" \"${GH_REPO-unset}\" >> \"$GH_LOG\"\nprintf '<%s>\\n' \"$@\" >> \"$GH_LOG\"\ncase \"$1\" in\n  api) case \"$*\" in *graphql*) cat >/dev/null; printf '%s' \"$GH_GRAPHQL_JSON\" ;; *) printf '%s' \"$GH_LIST_JSON\" ;; esac ;;\n  issue) if [ \"$2\" = create ]; then cat > \"$GH_BODY_LOG\"; printf 'https://github.com/project/checkout/issues/12\\n'; else cat >/dev/null; fi ;;\nesac\n").unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    let old_path = std::env::var_os("PATH").unwrap_or_default();
    let old_list = std::env::var_os("GH_LIST_JSON");
    let old_log = std::env::var_os("GH_LOG");
    let old_body_log = std::env::var_os("GH_BODY_LOG");
    let old_repo = std::env::var_os("GITHUB_REPOSITORY");
    let old_host = std::env::var_os("GH_HOST");
    let old_repo_env = std::env::var_os("GH_REPO");
    let old_role = std::env::var_os("AOE_AGENT_ROLE");
    fs::create_dir_all(root.join("gates")).unwrap();
    fs::write(
        root.join("gates/issues.json"),
        r#"{"game_review":1,"other_review":2,"nightly":3,"dev_ci":4,"goals":{"harness":5}}"#,
    )
    .unwrap();
    let title = "Do useful work";
    let print = fingerprint(title);
    let decoy_json = serde_json::json!([{
        "number": 4,
        "title": "Completely different title",
        "body": format!("{MARKER}{print} -->"),
        "labels": [{"name": "agent-found"}],
        "createdAt": "2026-01-01T00:00:00Z",
        "url": "https://api.github.com/repos/project/checkout/issues/4",
        "html_url": "https://github.com/project/checkout/issues/4"
    }]);
    unsafe {
        std::env::set_var(
            "PATH",
            format!("{}:{}", bin.display(), old_path.to_string_lossy()),
        );
        std::env::set_var("GH_LOG", &log);
        std::env::set_var("GH_BODY_LOG", temp.path().join("body.log"));
        std::env::set_var("GH_LIST_JSON", decoy_json.to_string());
        std::env::set_var("GH_GRAPHQL_JSON", GRAPHQL);
        std::env::set_var("GITHUB_REPOSITORY", "wrong/override");
        std::env::set_var("GH_HOST", "enterprise.example");
        std::env::set_var("GH_REPO", "wrong/override");
        std::env::remove_var("AOE_AGENT_ROLE");
    }
    let result = issue_with_input(
        &root,
        std::io::Cursor::new(
            b"Do useful work\nlabels: blocked\narea: harness\n\nBody text from stdin",
        ),
    );
    result.unwrap();
    let args = fs::read_to_string(&log).unwrap();
    assert!(!args.contains("<wrong/override>"));
    assert!(args.contains("<github.com/project/checkout>"));
    assert!(args.contains("GH_HOST=<unset> GH_REPO=<unset>"));
    assert!(args.contains("<--hostname>\n<github.com>"));
    let submitted = fs::read_to_string(temp.path().join("body.log")).unwrap();
    assert!(submitted.contains("Body text from stdin"));
    assert!(args.contains("<agent-found>"));
    assert!(args.contains("<blocked>"));
    assert!(
        args.contains("<graphql>"),
        "placed through the planning path: {args}"
    );
    assert!(
        args.contains("<create>"),
        "marker on a different title is not a duplicate"
    );

    let matching = serde_json::json!([{
        "number": 12,
        "title": title,
        "body": format!("{}\n\n{MARKER}{print} -->", "Body text"),
        "labels": [{"name": "agent-found"}],
        "createdAt": "2026-01-01T00:00:00Z",
        "url": "https://api.github.com/repos/project/checkout/issues/12",
        "html_url": "https://github.com/project/checkout/issues/12"
    }]);
    fs::write(&log, "").unwrap();
    unsafe { std::env::set_var("GH_LIST_JSON", matching.to_string()) };
    issue_with_input(
        &root,
        std::io::Cursor::new(b"Do useful work\narea: harness\n\nBody text"),
    )
    .unwrap();
    let duplicate_args = fs::read_to_string(&log).unwrap();
    assert!(duplicate_args.contains("<comment>"));
    assert!(!duplicate_args.contains("<create>"));

    let old_page: Vec<_> = (1..=501)
        .map(|number| {
            serde_json::json!({
                "number": number, "title": format!("Older task {number}"), "body": "", "labels": [],
                "created_at": format!("2026-01-{number:02}"), "url": "url"
            })
        })
        .collect();
    let late_duplicate = serde_json::json!({
        "number": 600, "title": title,
        "body": format!("Body\n\n{MARKER}{print} -->"),
        "labels": [{"name": "agent-found"}], "createdAt": "2026-01-01T00:00:00Z",
        "url": "https://api.github.com/repos/project/checkout/issues/600",
        "html_url": "https://github.com/project/checkout/issues/600"
    });
    unsafe {
        std::env::set_var(
            "GH_LIST_JSON",
            format!(
                "{}\n{}",
                serde_json::json!(old_page),
                serde_json::json!([late_duplicate])
            ),
        );
    }
    fs::write(&log, "").unwrap();
    issue_with_input(
        &root,
        std::io::Cursor::new(b"Do useful work\narea: harness\n\nBody text"),
    )
    .unwrap();
    let paged_args = fs::read_to_string(&log).unwrap();
    assert!(paged_args.contains("<--paginate>"));
    assert!(!paged_args.contains("<--slurp>"));
    assert!(paged_args.contains("<--hostname>\n<github.com>"));
    assert!(paged_args.contains("<comment>"));
    assert!(!paged_args.contains("<create>"));

    restore("PATH", Some(old_path));
    restore("GH_LIST_JSON", old_list);
    unsafe { std::env::remove_var("GH_GRAPHQL_JSON") };
    restore("GH_LOG", old_log);
    restore("GH_BODY_LOG", old_body_log);
    restore("GITHUB_REPOSITORY", old_repo);
    restore("GH_HOST", old_host);
    restore("GH_REPO", old_repo_env);
    restore("AOE_AGENT_ROLE", old_role);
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
fn body_validation_rejects_trailing_carriage_return_before_trim() {
    assert!(marked_body("summary\r", "title").is_err());
}

#[test]
fn allowed_multibyte_body_is_validated_and_stays_out_of_process_arguments() {
    let body = "界".repeat(43_680);
    let marked = marked_body(&body, "title").unwrap();
    assert!(marked.chars().count() < BODY_LIMIT);
    assert_eq!(marked.len(), body.len() + MARKER.len() + 23);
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
