use crate::native::part::PreflightPart;

#[test]
fn preflight_runs_only_the_requested_checks() {
    use PreflightPart::*;
    for (part, expected) in [
        (All, (true, true, false)),
        (Checks, (true, false, false)),
        (Unit, (false, true, false)),
        (Light, (false, false, true)),
    ] {
        assert_eq!(
            (part.runs_checks(), part.runs_unit(), part.runs_light()),
            expected,
            "{part:?}"
        );
    }
}

#[test]
fn broad_pr_matrix_includes_every_unit_group() {
    let ci = include_str!("../../../../../.github/workflows/ci.yml");
    let groups = ["harness", "simulation", "sdk", "rest"];
    assert!(ci.contains(&format!("groups='{}'", serde_json::json!(groups))));
    assert!(ci.contains("AOE_TEST_GROUP: \"${{ matrix.group }}\""));
    assert!(ci.contains("matrix: { include: '${{ fromJSON(needs.filter.outputs.static) }}' }"));
    for (name, expected) in [
        ("aoe-harness", "harness"),
        ("aoe-simulation", "simulation"),
        ("aoe-ai", "sdk"),
        ("aoe-server", "sdk"),
        ("aoe-sdk", "sdk"),
        ("future-crate", "rest"),
    ] {
        assert_eq!(super::group(name), expected);
    }
}
