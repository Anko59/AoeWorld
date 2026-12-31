//! An order as one row of the event log: what it is, for whom, where to, and its verdict.
use super::{AppliedOrder, Out};
use aoe_core::FIXED_SUBUNITS_PER_TILE;
use serde_json::Value;

impl super::HeadlessMatch {
    /// The kind of one queued action: its variant, or its first member's for a batch (`Each`).
    pub fn command_kind(action: &serde_json::Value) -> &'static str {
        let name = match action {
            serde_json::Value::Object(map) => match map.iter().next() {
                Some((name, inner)) if name == "CouncilPurchase" => {
                    return Self::command_kind(inner);
                }
                Some((name, inner)) if name == "Each" => {
                    return inner
                        .as_array()
                        .and_then(|a| a.first())
                        .map_or("other", Self::command_kind);
                }
                Some((name, _)) => name.as_str(),
                None => "",
            },
            serde_json::Value::String(name) => name.as_str(),
            _ => "",
        };
        match name {
            "Formation" | "MoveSelection" | "AttackSelection" => "formation",
            "Gather" => "gather",
            "Farm" | "FarmReseed" => "farm",
            "Hunt" => "hunt",
            "Move" | "CaptainPacify" => "move",
            "Stop" | "StopSelection" => "stop",
            "Build" | "BuildBridge" | "BuildWall" => "build",
            "Construct" => "construct",
            "Train" | "TrainBatch" | "Research" => "train",
            "ManagerReserve" | "StewardSettings" | "VassalSettings" | "CaptainMix"
            | "CaptainTraining" => "settings",
            "Attack" | "Raze" => "attack",
            _ => "other",
        }
    }
}

pub(super) fn write(out: &mut Out, order: &AppliedOrder, mut action: Value) -> std::io::Result<()> {
    let Some((mut name, body)) = split(&mut action) else {
        return Ok(());
    };
    let mut found = Found::default();
    if name == "Each" {
        // The same order for each unit of a selection: told once, by its own name.
        for each in body.as_array().into_iter().flatten() {
            if let Some((own, body)) = split(&mut each.clone()) {
                found.order(&own, &body);
                name = own;
            }
        }
    } else {
        found.order(&name, &body);
    }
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

/// The name of an order and what it holds.
fn split(action: &mut Value) -> Option<(String, Value)> {
    match action {
        Value::Object(fields) => {
            let (name, body) = fields.iter_mut().next()?;
            Some((name.clone(), body.take()))
        }
        Value::String(name) => Some((name.clone(), Value::Null)),
        _ => None,
    }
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
    fn order(&mut self, name: &str, body: &Value) {
        // Orders without field names: units first, then a target or a place.
        let items = match (name, body) {
            ("StopSelection", _) => std::slice::from_ref(body),
            ("TownBell", _) => return self.field("building_id", body),
            ("BackToWork", _) => return self.field("entity_id", body),
            ("AlliedFlare", _) => return self.field("origin", body),
            ("Unload", _) => {
                self.field("entity_id", &body["transport_id"]);
                return self.field("origin", &body["destination"]);
            }
            (_, Value::Array(items)) => items.as_slice(),
            _ => return self.read(body),
        };
        for (index, item) in items.iter().enumerate() {
            let field = match item {
                Value::Array(_) => "unit_ids",
                Value::Object(_) if name.starts_with("Patrol") => "destination",
                Value::Object(_) => "origin",
                _ if index == 0 => "entity_id",
                _ => "target_id",
            };
            self.field(field, item);
        }
    }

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
            "entity_id" | "steward_id" | "monk" | "abbot_id" | "ranger_id" | "governor_id"
            | "vassal_id" => {
                self.units += usize::from(value.is_number());
                self.unit = self.unit.or(value.as_i64());
            }
            "target_id" | "animal_id" | "building_id" | "farm_id" | "resource_id" | "relic"
            | "transport_id" | "monastery" | "Resource" | "Building" | "Animal" => {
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
