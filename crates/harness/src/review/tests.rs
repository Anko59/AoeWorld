use super::{Report, answer, reviewer};
#[test]
fn a_grade_alone_cannot_override_a_blocker() {
    let ok = r#"{"grade":7,"summary":"Read the diff","findings":[]}"#;
    assert!(Report::parse(ok).unwrap().passed());
    assert!(!Report::parse(&ok.replace('7', "6")).unwrap().passed());
    assert!(Report::parse(&ok.replace('7', "11")).is_err());
    let major = r#"{"severity":"major","detail":"fixes #3","test_integrity":true}"#;
    let report = Report::parse(&ok.replace("[]", &format!("[{major}]"))).unwrap();
    assert!(!report.passed());
    assert!(!report.markdown().contains("fixes #3"));
}

#[test]
fn codex_reviews_where_installed_unless_claude_is_asked_for() {
    for name in [None, Some(""), Some("codex")] {
        let command = reviewer(name, true).unwrap();
        assert_eq!(command.get_program(), "codex");
        assert!(command.get_args().any(|arg| arg == "read-only"));
    }
    for (name, codex) in [(Some("claude"), true), (None, false)] {
        assert_eq!(reviewer(name, codex).unwrap().get_program(), "claude");
    }
    assert!(reviewer(Some("nobody"), true).is_err());
}
#[test]
fn both_reviewers_answers_are_read() {
    let report = r#"{"grade":8,"summary":"Read the diff","findings":[]}"#;
    assert_eq!(answer(report.as_bytes()).unwrap(), report);
    let wrapped = |error| serde_json::json!({"result": report, "is_error": error}).to_string();
    assert_eq!(answer(wrapped(false).as_bytes()).unwrap(), report);
    assert!(answer(wrapped(true).as_bytes()).is_err());
}
