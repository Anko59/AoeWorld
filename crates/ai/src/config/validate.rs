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
            if number == 0.0 && reference != 0.0 {
                return Err(format!("{path} must be non-zero"));
            }
        }
        Value::String(_) | Value::Bool(_) => {}
    }
    Ok(())
}
