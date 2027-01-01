use super::{
    Finding, Report, answer, judge,
    memory::{Memory, Plan, plan},
    reviewer,
};

const MAJOR: &str = r#"{"severity":"major","detail":"a.rs:1 wrong","test_integrity":false}"#;

fn report(findings: &str, rulings: &str) -> Report {
    Report::parse(&format!(
        r#"{{"grade":5,"summary":"Read","findings":[{findings}],"rulings":[{rulings}]}}"#
    ))
    .unwrap()
}

fn ruling(stands: bool) -> String {
    format!(r#"{{"id":1,"stands":{stands},"evidence":"b.rs:2"}}"#)
}

/// Judges with these answers in turn; gives the report and how many sessions ran.
fn judged(open: Vec<Finding>, answers: &[Report]) -> (Report, usize) {
    let mut asked = 0;
    let result = judge("the change", open, |_, rulings| {
        asked += 1;
        answers[asked - 1].clone().ruling_on(rulings)
    });
    (result.unwrap(), asked)
}

#[test]
fn a_second_session_decides_what_blocks() {
    let found = report(MAJOR, "");
    for stands in [true, false] {
        let (result, asked) = judged(vec![], &[found.clone(), report("", &ruling(stands))]);
        assert_eq!((result.passed(), asked), (!stands, 2));
        assert_eq!(result.findings.len(), 1, "a refuted finding stays visible");
    }
    assert_eq!(judged(vec![], &[report("", "")]).1, 1);
}

#[test]
fn a_later_review_settles_the_earlier_findings() {
    let open = report(MAJOR, "").findings;
    assert!(
        judged(open.clone(), &[report("", &ruling(false))])
            .0
            .passed()
    );
    assert!(
        !judged(open.clone(), &[report("", &ruling(true))])
            .0
            .passed()
    );
    for rulings in [String::new(), ruling(false).replace("b.rs:2", " ")] {
        assert!(judge("", open.clone(), |_, n| report("", &rulings).ruling_on(n)).is_err());
    }
}

#[test]
fn a_branch_is_read_once_and_its_fixes_at_most_three_times() {
    assert_eq!(plan(None, "h0", ""), Ok(Plan::Full));
    let mut memory = Memory::next(None, "h0", "", report(MAJOR, ""));
    assert!(plan(Some(&memory), "h0", "").is_err(), "nothing was fixed");
    assert!(plan(Some(&memory), "h0", "explained").is_ok());
    for (since, head) in [("h0", "h1"), ("h1", "h2"), ("h2", "h3")] {
        assert_eq!(plan(Some(&memory), head, ""), Ok(Plan::Since(since.into())));
        memory = Memory::next(Some(&memory), head, "", report(MAJOR, ""));
    }
    for head in ["h3", "h4"] {
        assert!(plan(Some(&memory), head, "").unwrap_err().contains("split"));
    }
    let passed = judged(vec![], &[report("", "")]).0;
    memory = Memory::next(Some(&memory), "h4", "", passed);
    assert_eq!(plan(Some(&memory), "h5", ""), Ok(Plan::Since("h4".into())));
    memory = Memory::next(Some(&memory), "h5", "", report(MAJOR, ""));
    assert_eq!(memory.checks, 0, "a pass settles what came before");
}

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

#[test]
fn a_rewritten_branch_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| crate::ship::git::git(dir.path(), args).unwrap();
    let name = ["-c", "user.name=a", "-c", "user.email=a@example.invalid"];
    let commit = |text: &str, parent: &[&str]| {
        let tree = git(&["write-tree"]);
        let head = git(&[&name[..], &["commit-tree", &tree, "-m", text], parent].concat());
        git(&["update-ref", "HEAD", &head]);
        head
    };
    git(&["init", "-q", "-b", "feature", "--template="]);
    let first = commit("first", &[]);
    let mut memory = Memory::next(None, &first, "", report(MAJOR, ""));
    memory.checks = 2;
    memory.save(dir.path(), "feature").unwrap();
    let next = || {
        let memory = Memory::load(dir.path(), "feature").unwrap().unwrap();
        (plan(Some(&memory), "new", "").unwrap(), memory.checks)
    };
    commit("more", &["-p", &first]);
    assert_eq!(next(), (Plan::Since(first), 2));
    commit("rewritten", &[]);
    assert_eq!(next(), (Plan::Full, 2), "amending wins no new checks");
}
