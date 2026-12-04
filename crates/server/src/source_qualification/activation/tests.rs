use super::*;
#[test]
fn activation_component_diagnostic_keeps_explicit_bounds() {
    assert_eq!(
        ACTIVATION_COMPONENT_POLICY,
        "ordinary-bounded-component-diagnostic-v1"
    );
    assert_eq!(MAX_ACTIVATION_COMPONENT_TILES, 65_536);
    assert_eq!(MAX_ACTIVATION_COMPONENT_PROBE_WORK, 524_288);
}
