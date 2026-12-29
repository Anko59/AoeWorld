use super::Report;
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
