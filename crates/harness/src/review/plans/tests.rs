use super::{LENSES, Subject, Verdict, run};
use crate::review::{protocol::Status, session::Ask};
use std::{fs, path::Path, sync::Mutex};

fn root() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = vec!["gates/review/plan.md".to_owned()];
    files.extend(LENSES.iter().map(|l| format!("gates/review/lenses/{l}.md")));
    for file in files {
        let target = temp.path().join(&file);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(repo.join(&file), target).unwrap();
    }
    temp
}

fn subject() -> Subject {
    Subject {
        path: "docs/plans/7-x.md".into(),
        plan: "# Plan: x\n".into(),
        story: "x: the owner's words".into(),
        experiment: false,
    }
}

const MAJOR: &str = r#"{"file": "Design", "line": null, "severity": "major", "category": "design", "claim": "a scan per unit per tick", "trigger": "the design walks every unit", "expected_vs_actual": "indexed vs scan", "evidence": "rows.json"}"#;

/// Round 1 answers by lens; round 2 votes on whatever is shown.
struct Script {
    grades: [u8; 3],
    major_from: Option<usize>,
    vote: &'static str,
    sessions: Mutex<usize>,
}

impl Ask for Script {
    fn all(&self, prompts: Vec<String>) -> Vec<Result<String, String>> {
        *self.sessions.lock().unwrap() += prompts.len();
        prompts
            .iter()
            .map(|p| {
                if p.contains("## Round 2") {
                    let ids: Vec<&str> = p
                        .lines()
                        .filter_map(|l| l.strip_prefix("### ")?.split(' ').next())
                        .collect();
                    let votes: Vec<String> = ids
                        .iter()
                        .map(|id| {
                            format!(
                                r#"{{"id": "{id}", "verdict": "{}", "evidence": "e"}}"#,
                                self.vote
                            )
                        })
                        .collect();
                    return Ok(format!(r#"{{"verdicts": [{}]}}"#, votes.join(",")));
                }
                let lens = LENSES
                    .iter()
                    .position(|l| {
                        p.contains(&format!(
                            "# Lens: {}",
                            l.replace('-', " ")
                                .replace("performance scale", "performance and scale")
                        ))
                    })
                    .unwrap();
                let finding = if self.major_from == Some(lens) {
                    MAJOR
                } else {
                    ""
                };
                Ok(format!(
                    r#"{{"grade": {}, "summary": "ok", "findings": [{finding}]}}"#,
                    self.grades[lens]
                ))
            })
            .collect()
    }
}

fn script(grades: [u8; 3], major_from: Option<usize>, vote: &'static str) -> Script {
    Script {
        grades,
        major_from,
        vote,
        sessions: Mutex::new(0),
    }
}

fn verdict(script: &Script) -> Verdict {
    let temp = root();
    run(temp.path(), &subject(), script).unwrap()
}

#[test]
fn every_lens_at_eight_with_no_finding_passes_in_one_round() {
    let ask = script([8, 9, 10], None, "upheld");
    let v = verdict(&ask);
    assert!(v.passes(), "{}", v.markdown("p"));
    assert_eq!(*ask.sessions.lock().unwrap(), 3);
    assert!(
        v.markdown("docs/plans/7-x.md")
            .contains("**Plan review of `docs/plans/7-x.md`: PASS**")
    );
}

#[test]
fn one_lens_below_eight_fails() {
    let v = verdict(&script([9, 7, 9], None, "upheld"));
    assert!(!v.passes());
    assert!(v.markdown("p").contains("FAIL"));
}

#[test]
fn a_major_finding_the_others_uphold_blocks_and_caps_its_lens() {
    let ask = script([9, 9, 9], Some(2), "upheld");
    let v = verdict(&ask);
    assert_eq!(
        *ask.sessions.lock().unwrap(),
        5,
        "three blind sessions, two votes"
    );
    assert_eq!(v.findings[0].status, Status::Confirmed);
    assert_eq!(v.lenses[2].grade, 7, "capped by its own confirmed major");
    assert_eq!(v.lenses[0].grade, 9);
    assert!(!v.passes());
}

#[test]
fn a_major_finding_the_others_refute_does_not_block() {
    let v = verdict(&script([9, 9, 9], Some(0), "refuted"));
    assert_eq!(v.findings[0].status, Status::Refuted);
    assert!(v.passes(), "{}", v.markdown("p"));
}

#[test]
fn a_session_with_no_usable_answer_leaves_the_review_incomplete() {
    struct Down;
    impl Ask for Down {
        fn all(&self, prompts: Vec<String>) -> Vec<Result<String, String>> {
            prompts
                .iter()
                .map(|_| Err("reviewer session failed".into()))
                .collect()
        }
    }
    let temp = root();
    let v = run(temp.path(), &subject(), &Down).unwrap();
    assert!(!v.passes());
    assert_eq!(v.failures.len(), 3);
    assert!(v.markdown("p").contains("Incomplete review"));
}

#[test]
fn an_unreadable_grade_is_asked_again_once() {
    struct Mumble(Mutex<usize>);
    impl Ask for Mumble {
        fn all(&self, prompts: Vec<String>) -> Vec<Result<String, String>> {
            let mut n = self.0.lock().unwrap();
            *n += 1;
            let first = *n == 1;
            prompts
                .iter()
                .map(|_| {
                    Ok(if first {
                        r#"{"grade": 11, "summary": "x"}"#.into()
                    } else {
                        r#"{"grade": 9, "summary": "x"}"#.to_owned()
                    })
                })
                .collect()
        }
    }
    let temp = root();
    let ask = Mumble(Mutex::new(0));
    let v = run(temp.path(), &subject(), &ask).unwrap();
    assert!(v.passes());
    assert_eq!(*ask.0.lock().unwrap(), 2);
}
