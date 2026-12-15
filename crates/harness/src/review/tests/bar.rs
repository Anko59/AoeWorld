//! The merge bar of 7 (2026-10-19): a grade at the bar passes only while no major or
//! critical finding stands.
#[test]
fn a_seven_passes_only_without_a_blocking_finding() {
    let mut report = super::closing::report("a", 1, 7, &[]);
    report.merge_grade = 7;
    assert!(
        report.passes(),
        "7 with nothing confirmed passes at the bar of 7"
    );
    let mut major = report.clone();
    let mut confirmed = super::finding(
        "F1",
        0,
        crate::review::protocol::Severity::Major,
        "correctness",
        &[],
    );
    confirmed.status = crate::review::protocol::Status::Confirmed;
    major.findings.push(confirmed);
    assert!(
        !major.passes(),
        "a standing major finding still blocks at 7"
    );
}

#[test]
fn a_disputed_major_counts_as_minor_and_a_disputed_critical_still_blocks() {
    let mut report = super::closing::report("a", 1, 7, &[]);
    report.merge_grade = 7;
    for (severity, passes) in [
        (crate::review::protocol::Severity::Major, true),
        (crate::review::protocol::Severity::Critical, false),
    ] {
        let mut disputed = report.clone();
        let mut finding = super::finding("F1", 0, severity, "correctness", &[]);
        finding.status = crate::review::protocol::Status::Disputed;
        disputed.findings.push(finding);
        assert_eq!(disputed.passes(), passes, "disputed {severity:?}");
    }
}
