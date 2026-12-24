//! An order as one row of the event log: what it is, for whom, where to, and its verdict.
use super::{AppliedOrder, Out};
use aoe_core::FIXED_SUBUNITS_PER_TILE;
use serde_json::Value;

pub(super) fn write(out: &mut Out, order: &AppliedOrder) -> std::io::Result<()> {
    let mut action: Value = serde_json::from_str(&order.order).unwrap_or_default();
    let (name, body) = match &mut action {
        Value::Object(fields) => match fields.iter_mut().next() {
            Some((name, body)) => (name.clone(), body.take()),
            None => return Ok(()),
        },
        Value::String(name) => (name.clone(), Value::Null),
        _ => return Ok(()),
    };
    let mut found = Found::default();
    found.read(&body);
    let number = |value: Option<i64>| value.map_or(String::new(), |v| v.to_string());
    super::write(
        out,
        format_args!(
            "orders\t{}\t{}\t{name}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{body}",
            order.tick,
            order.player.0,
            order.result,
            found.units.max(1),
            number(found.unit),
            number(found.target),
            number(found.at.map(|at| at.0)),
            number(found.at.map(|at| at.1)),
        ),
    )
}

/// What an order says of itself, whichever kind it is.
#[derive(Default)]
struct Found {
    /// How many units it is for, and the first of them.
    units: usize,
    unit: Option<i64>,
    target: Option<i64>,
    at: Option<(i64, i64)>,
}

impl Found {
    /// Picks up what the fields of an order say, those inside others too.
    fn read(&mut self, value: &Value) {
        match value {
            Value::Array(items) => items.iter().for_each(|item| self.read(item)),
            Value::Object(fields) => {
                for (name, value) in fields {
                    self.field(name, value);
                    self.read(value);
                }
            }
            _ => {}
        }
    }

    fn field(&mut self, name: &str, value: &Value) {
        match name {
            "unit_ids" | "entity_ids" | "builder_ids" => {
                let ids = value.as_array().map_or(&[][..], Vec::as_slice);
                self.units += ids.len();
                self.unit = self.unit.or(ids.first().and_then(Value::as_i64));
            }
            "entity_id" | "steward_id" | "monk" => self.unit = self.unit.or(value.as_i64()),
            "target_id" | "animal_id" | "building_id" | "farm_id" | "resource_id" | "relic" => {
                self.target = self.target.or(value.as_i64());
            }
            "destination" | "Ground" | "origin" | "from" => {
                let number = |axis: &str| value.get(axis).and_then(Value::as_i64);
                if let (Some(x), Some(y)) = (number("x"), number("y")) {
                    // Destinations are exact positions, building sites are tiles.
                    let scale = match name {
                        "destination" | "Ground" => i64::from(FIXED_SUBUNITS_PER_TILE),
                        _ => 1,
                    };
                    self.at = self.at.or(Some((x.div_euclid(scale), y.div_euclid(scale))));
                }
            }
            _ => {}
        }
    }
}
