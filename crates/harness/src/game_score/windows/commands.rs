//! The Rust AI's commands by kind in each window (#1524 W3: "commands per tick by kind"), read
//! from the order log the match keeps: one line per applied order, `tick player sequence result
//! order`, the order as the server's queued action in JSON.
use std::collections::BTreeMap;

use super::{Minute, WindowReport};

/// The kinds the comment shows, in this order; every other kind counts as `other`.
pub(in crate::game_score) const KINDS: [&str; 13] = [
    "formation",
    "gather",
    "farm",
    "hunt",
    "move",
    "stop",
    "build",
    "construct",
    "train",
    "settings",
    "attack",
    "other",
    "total",
];

/// The kind of one queued action: its variant, or its first member's for a batch (`Each`).
fn kind(action: &serde_json::Value) -> &'static str {
    let name = match action {
        serde_json::Value::Object(map) => match map.iter().next() {
            Some((name, inner)) if name == "Each" => {
                return inner
                    .as_array()
                    .and_then(|a| a.first())
                    .map_or("other", kind);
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
        "Move" | "GeneralMoveAlone" => "move",
        "Stop" | "StopSelection" => "stop",
        "Build" | "BuildBridge" | "BuildWall" => "build",
        "Construct" => "construct",
        "Train" | "TrainBatch" | "Research" => "train",
        "StewardSettings" | "VassalSettings" | "GeneralMix" | "GeneralTraining" => "settings",
        "Attack" => "attack",
        _ => "other",
    }
}

/// Count each log line's kind once, by the run tick it was applied at (`world tick - start`).
fn counted(lines: &[String], start: u64) -> Vec<(u64, &'static str)> {
    lines
        .iter()
        .filter_map(|line| {
            let mut parts = line.splitn(5, ' ');
            let tick: u64 = parts.next()?.parse().ok()?;
            let order = parts.nth(3)?;
            let action = serde_json::from_str(order).unwrap_or(serde_json::Value::Null);
            Some((tick.saturating_sub(start), kind(&action)))
        })
        .collect()
}

fn between(orders: &[(u64, &'static str)], from: u64, to: u64) -> BTreeMap<String, u64> {
    let mut counts: BTreeMap<String, u64> = KINDS.iter().map(|k| ((*k).to_owned(), 0)).collect();
    for (_, kind) in orders
        .iter()
        .filter(|(tick, _)| *tick > from && *tick <= to)
    {
        *counts.entry((*kind).to_owned()).or_default() += 1;
        *counts.entry("total".to_owned()).or_default() += 1;
    }
    counts
}

/// Fill `service.ai_commands` of every window and minute from the order log.
pub(in crate::game_score) fn fill(
    windows: &mut [WindowReport],
    series: &mut [Minute],
    lines: &[String],
    start: u64,
) {
    let orders = counted(lines, start);
    for window in windows {
        window.service.ai_commands = between(&orders, window.from_tick, window.to_tick);
    }
    for minute in series {
        minute.service.ai_commands = between(&orders, minute.from_tick, minute.to_tick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batches_count_as_their_members_and_windows_split_by_run_tick() {
        let lines: Vec<String> = [
            r#"1001 3 1 Accepted {"Each":[{"Gather":{"unit":1,"resource":2}}]}"#,
            r#"1002 3 2 Accepted {"Formation":{"units":[]}}"#,
            r#"1003 3 3 RejectedFarmUnavailable {"Farm":{"unit":1,"farm":9}}"#,
            r#"1003 3 4 Accepted {"Garrison":{"unit":1}}"#,
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let orders = counted(&lines, 1000);
        let first = between(&orders, 0, 2);
        assert_eq!(
            (first["gather"], first["formation"], first["total"]),
            (1, 1, 2)
        );
        let second = between(&orders, 2, 3);
        assert_eq!(
            (second["farm"], second["other"], second["total"]),
            (1, 1, 2)
        );
        assert_eq!(second.len(), KINDS.len());
    }
}
