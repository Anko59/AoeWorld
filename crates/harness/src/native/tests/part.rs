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
