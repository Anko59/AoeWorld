//! The before/after table of `make measure`, from three save-replay reports: the merge base at
//! one worker, the head at one worker, and the head at six (the determinism check).
use serde_json::Value;

/// The three reports of one measurement.
pub(crate) struct Reports<'a> {
    pub(crate) base: &'a Value,
    pub(crate) head: &'a Value,
    pub(crate) head_six: &'a Value,
}

fn run(report: &Value) -> Option<&Value> {
    report.pointer("/runs/0")
}

fn number(report: &Value, pointer: &str) -> Option<f64> {
    run(report)?.pointer(pointer)?.as_f64()
}

fn hash(report: &Value) -> String {
    run(report)
        .and_then(|r| r.get("final_hash"))
        .and_then(Value::as_str)
        .map_or_else(|| "—".to_owned(), |h| h.chars().take(12).collect())
}

/// `1,234` or `1,234.5 M` (millions of instructions); `—` for no value.
fn show(value: Option<f64>, millions: bool) -> String {
    let Some(value) = value else {
        return "—".to_owned();
    };
    let (value, unit) = if millions {
        (value / 1e6, " M")
    } else {
        (value, "")
    };
    let whole = value.round() as i64;
    let digits = whole.abs().to_string();
    let mut grouped = String::new();
    for (at, c) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    format!("{}{grouped}{unit}", if whole < 0 { "-" } else { "" })
}

fn change(base: Option<f64>, head: Option<f64>) -> String {
    match (base, head) {
        (Some(b), Some(h)) if b != 0.0 => format!("{:+.1}%", (h - b) / b * 100.0),
        (Some(b), Some(h)) if b == h => "0".to_owned(),
        _ => "—".to_owned(),
    }
}

/// The table, as Markdown: instructions, the movement and combat phases, the guards, the
/// counters the plan names (`counters.<name>`), and the final hashes.
pub(crate) fn render(
    issue: u64,
    revisions: (&str, &str),
    reports: &Reports,
    counters: &[String],
) -> String {
    let mut rows: Vec<(String, &str, bool)> = vec![
        (
            "instructions per tick, median".into(),
            "/total_instructions_per_tick/p50",
            true,
        ),
        (
            "instructions per tick, mean".into(),
            "/total_instructions_per_tick/mean",
            true,
        ),
        (
            "movement phase, median".into(),
            "/phases_instructions/movement/p50",
            true,
        ),
        (
            "movement phase, mean".into(),
            "/phases_instructions/movement/mean",
            true,
        ),
        (
            "combat phase, median".into(),
            "/phases_instructions/combat/p50",
            true,
        ),
        (
            "combat phase, mean".into(),
            "/phases_instructions/combat/mean",
            true,
        ),
        ("guard: hits".into(), "/combat_quality/hits", false),
        (
            "guard: kills".into(),
            "/combat_quality/kills_in_window",
            false,
        ),
        (
            "guard: units arrived".into(),
            "/movement_progress/arrived_units",
            false,
        ),
    ];
    // A revision whose replay reports no `counters` (before #1811) gets a note, not empty rows.
    let reported = |r: &Value| run(r).and_then(|r| r.get("counters")).is_some();
    let counted = reported(reports.base) || reported(reports.head);
    let pointers: Vec<String> = counters.iter().map(|c| format!("/counters/{c}")).collect();
    if counted {
        for (name, pointer) in counters.iter().zip(&pointers) {
            rows.push((format!("counters.{name}"), pointer.as_str(), false));
        }
    }
    let measured =
        |r: &Value| r.get("instructions_counted").and_then(Value::as_bool) != Some(false);
    let mut out = String::new();
    if !measured(reports.base) || !measured(reports.head) {
        out.push_str("**Warning: instructions were not counted on this host (no PMU access); the instruction rows are not measurements.**\n\n");
    }
    out.push_str(&format!(
        "## `make measure` for #{issue}\n\nSave replay, base `{}` → head `{}`, one worker (instructions per tick, ticks of the recording).\n\n| | base | head | change |\n|---|---:|---:|---:|\n",
        revisions.0, revisions.1
    ));
    for (label, pointer, millions) in rows {
        let (b, h) = (number(reports.base, pointer), number(reports.head, pointer));
        out.push_str(&format!(
            "| {label} | {} | {} | {} |\n",
            show(b, millions),
            show(h, millions),
            change(b, h)
        ));
    }
    if !counted && !counters.is_empty() {
        out.push_str(&format!(
            "\nCounters the plan names ({}): neither revision's replay reports `counters`.\n",
            counters.join(", ")
        ));
    }
    let (one, six) = (hash(reports.head), hash(reports.head_six));
    out.push_str(&format!(
        "\nFinal hash: base `{}`; head `{one}` at 1 worker, `{six}` at 6 workers: {}.\n",
        hash(reports.base),
        if one == six && one != "—" {
            "deterministic"
        } else {
            "**DIFFERENT: not deterministic across worker counts**"
        }
    ));
    out
}

/// The counters a plan names: every `counters.<name>` in the issue body, once, in order.
pub(crate) fn named_counters(body: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (at, _) in body.match_indices("counters.") {
        let name: String = body[at + "counters.".len()..]
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
            .collect();
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}
