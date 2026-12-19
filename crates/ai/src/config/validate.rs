use serde_json::Value;

pub(super) fn numbers(value: &Value, default: &Value, path: &str) -> Result<(), String> {
    match value {
        Value::Object(fields) => {
            for (key, field) in fields {
                numbers(field, &default[key], &format!("{path}.{key}"))?;
            }
        }
        Value::Array(items) => {
            // Extra army_mix entries share the same tuple shape and weight constraints.
            for (index, item) in items.iter().enumerate() {
                let reference = default.get(index).unwrap_or(&default[0]);
                numbers(item, reference, &format!("{path}[{index}]"))?;
            }
        }
        // serde_json serializes non-finite floats as null.
        Value::Null | Value::Number(_) => {
            let number = value
                .as_f64()
                .filter(|n| n.is_finite())
                .ok_or_else(|| format!("{path} must be finite"))?;
            let reference = default.as_f64().unwrap_or_default();
            if number < 0.0 && reference >= 0.0 {
                return Err(format!("{path} must be non-negative"));
            }
            if number == 0.0 && requires_positive(path) {
                return Err(format!("{path} must be positive"));
            }
        }
        Value::String(_) | Value::Bool(_) => {}
    }
    Ok(())
}

fn requires_positive(path: &str) -> bool {
    matches!(
        path,
        // Build order and fortification divide villager counts by these thresholds.
        "$.expand_workers_per_center" | "$.fort_workers_per_tower"
            // Worker view, fort alerts and combat divide tile coordinates with div_euclid.
            | "$.worker_view_cell_tiles"
            | "$.fort_alert_cell"
            | "$.army_muster_tiles"
            | "$.combat_engage_tiles"
            | "$.march_group_tiles"
            // Roster scoring divides counter and siege bonuses by their caps.
            | "$.army_counter_bonus_cap"
            | "$.army_siege_bonus_cap"
            // March and defence split groups with slice::chunks.
            | "$.march_group_members"
    )
}
