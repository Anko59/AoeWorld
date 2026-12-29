//! `Config` keeps every tunable and default of `ai/aoe_ai/config.py`, by the same names.
use crate::config::Config;

#[test]
fn candidate_zero_is_valid_except_for_divisors_and_group_sizes() {
    let disabled = Config {
        generals: 0,
        ..Config::default()
    };
    disabled.validate_against_default().unwrap();
    for field in [
        "expand_workers_per_center",
        "fort_workers_per_tower",
        "worker_view_cell_tiles",
        "fort_alert_cell",
        "army_muster_tiles",
        "combat_engage_tiles",
        "march_group_tiles",
        "army_counter_bonus_cap",
        "army_siege_bonus_cap",
        "march_group_members",
    ] {
        let config: Config = serde_json::from_value(serde_json::json!({(field): 0})).unwrap();
        let error = config.validate_against_default().unwrap_err();
        assert_eq!(error, format!("$.{field} must be positive"));
    }
}
