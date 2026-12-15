use super::super::{
    Ask, Plan, Tier,
    protocol::{ARBITER, Cast, Severity, Status, Vote, cap},
    review_with,
};
use super::{finding, flow::fixture};
use crate::agents::Runtime;
use std::sync::Mutex;

const MAJOR: &str = r#"{"findings": [{"file": "README.md", "line": 1, "severity": "major", "category": "correctness", "claim": "wrong text", "trigger": "read it", "expected_vs_actual": "base vs changed", "evidence": "README.md:1"}]}"#;
const MINOR: &str = r#"{"findings": [{"file": "README.md", "line": 1, "severity": "minor", "category": "correctness", "claim": "small", "trigger": "x", "expected_vs_actual": "y", "evidence": "z"}]}"#;

struct Arbitrated {
    first: &'static str,
    ruling: &'static str,
    strong: Mutex<Vec<String>>,
}

impl Ask for Arbitrated {
    fn all(&self, prompts: Vec<String>) -> Vec<Result<String, String>> {
        prompts
            .iter()
            .map(|p| {
                Ok(
                    if p.contains("# Correctness breaker") || p.contains("# Quick reviewer") {
                        self.first.into()
                    } else {
                        r#"{"findings": []}"#.into()
                    },
                )
            })
            .collect()
    }

    fn strong(&self, prompts: Vec<String>) -> Vec<Result<String, String>> {
        self.strong.lock().unwrap().extend(prompts.clone());
        prompts.iter().map(|_| Ok(self.ruling.into())).collect()
    }
}

fn ask(first: &'static str, ruling: &'static str) -> Arbitrated {
    Arbitrated {
        first,
        ruling,
        strong: Mutex::new(Vec::new()),
    }
}

fn run(tier: Tier, ask: &Arbitrated) -> super::super::Report {
    let temp = fixture("README.md");
    review_with(temp.path(), tier, Runtime::Claude, "", &Plan::Full, ask).unwrap()
}

#[test]
fn the_arbiter_upholds_a_major_and_it_counts_in_full() {
    let ask = ask(
        MAJOR,
        r#"{"rulings": [{"id": "F1", "ruling": "upheld", "evidence": "README.md:1 changed"}]}"#,
    );
    let report = run(Tier::High, &ask);
    let finding = &report.findings[0];
    assert_eq!(finding.status, Status::Confirmed);
    assert_eq!(finding.votes.last().unwrap().reviewer, ARBITER);
    assert_eq!(
        report.grade, 7,
        "an upheld major caps at 7, not as a disputed one"
    );
    assert!(
        report
            .markdown()
            .contains("arbiter: Upheld — README.md:1 changed")
    );
    let prompts = ask.strong.lock().unwrap();
    assert_eq!(
        prompts.len(),
        1,
        "one session rules on every disputed finding"
    );
    assert!(prompts[0].contains("# Arbiter") && prompts[0].contains("### F1"));
}

#[test]
fn the_arbiter_can_refute_a_major() {
    let ask = ask(
        MAJOR,
        r#"{"rulings": [{"id": "F1", "ruling": "refuted", "evidence": "README.md:1 is fine"}]}"#,
    );
    let report = run(Tier::High, &ask);
    assert_eq!(report.findings[0].status, Status::Refuted);
    assert!(report.passes(), "{}", report.markdown());
    assert!(report.markdown().contains("arbiter: Refuted"));
}

#[test]
fn without_a_usable_ruling_the_review_is_incomplete() {
    for answer in [
        "not json",
        r#"{"rulings":[]}"#,
        r#"{"rulings":[{"id":"F1","ruling":"refuted"}]}"#,
        r#"{"rulings":[{"id":"F1","ruling":"upheld","evidence":"a"},{"id":"F1","ruling":"refuted","evidence":"b"}]}"#,
        r#"{"rulings": [{"id": "F1", "ruling": "maybe"}]}"#,
    ] {
        let ask = ask(MAJOR, answer);
        let report = run(Tier::High, &ask);
        assert_eq!(report.findings[0].status, Status::Disputed);
        assert!(!report.complete());
        assert!(!report.passes());
        assert_eq!(
            ask.strong.lock().unwrap().len(),
            2,
            "one retry, then give up"
        );
    }
}

#[test]
fn rulings_on_unknown_findings_change_nothing() {
    let ask = ask(
        MAJOR,
        r#"{"rulings": [{"id": "F9", "ruling": "refuted", "evidence": "x"}]}"#,
    );
    let report = run(Tier::High, &ask);
    assert_eq!(report.findings[0].status, Status::Disputed);
}

#[test]
fn every_tier_verifies_major_findings_and_skips_minor_ones() {
    let ruling = r#"{"rulings":[{"id":"F1","ruling":"upheld","evidence":"x"}]}"#;
    for tier in [Tier::Low, Tier::Medium, Tier::High, Tier::Xhigh, Tier::Max] {
        let major = ask(MAJOR, ruling);
        let report = run(tier, &major);
        assert!(report.complete() && !report.passes());
        assert_eq!(major.strong.lock().unwrap().len(), 1);
        let minor = ask(MINOR, ruling);
        let report = run(tier, &minor);
        assert!(report.passes());
        assert_eq!(report.rounds, 1);
        assert_eq!(report.findings[0].status, Status::Advisory);
        assert!(minor.strong.lock().unwrap().is_empty());
    }
}

#[test]
fn one_session_must_rule_on_each_blocker_exactly_once() {
    let both = r#"{"findings":[{"severity":"major","category":"test-integrity","claim":"weak assertion"},{"severity":"critical","claim":"wrong input"}]}"#;
    for answer in [
        r#"{"rulings":[{"id":"F1","ruling":"refuted","evidence":"a"}]}"#,
        r#"{"rulings":[{"id":"F1","ruling":"refuted","evidence":"a"},{"id":"F1","ruling":"upheld","evidence":"b"}]}"#,
    ] {
        let report = run(Tier::Medium, &ask(both, answer));
        assert!(!report.complete() && !report.passes());
        assert!(report.findings.iter().all(|f| f.votes.is_empty()));
    }
    let verifier = ask(
        both,
        r#"{"rulings":[{"id":"F2","ruling":"refuted","evidence":"a"},{"id":"F1","ruling":"upheld","evidence":"b"}]}"#,
    );
    let report = run(Tier::High, &verifier);
    assert!(report.complete() && !report.passes());
    assert_eq!(report.grade, 4);
    assert_eq!(verifier.strong.lock().unwrap().len(), 1);
}

#[test]
fn an_upheld_ruling_is_not_lowered_by_the_split_votes_it_settled() {
    let mut f = finding(
        "F1",
        0,
        Severity::Major,
        "spec",
        &[(1, 2, Vote::Upheld), (2, 2, Vote::Refuted)],
    );
    assert_eq!(
        cap(std::slice::from_ref(&f)),
        10,
        "disputed: one severity lower"
    );
    f.votes.push(Cast {
        reviewer: ARBITER,
        round: 3,
        vote: Vote::Upheld,
        evidence: "x".into(),
    });
    f.status = Status::Confirmed;
    assert_eq!(cap(&[f]), 7);
}
