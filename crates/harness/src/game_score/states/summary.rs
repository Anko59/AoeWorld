//! What the nightly job says: the job summary (one line per state, what the management layers did,
//! the size of the set) and the two outputs the workflow reads (whether to save, under which key).
use super::describe::{Layer, grouped};
use super::manifest::{Manifest, Minute};
use super::variable;
use std::{fs::OpenOptions, io::Write, path::Path};

/// The game minutes the timeline table shows.
const EVERY: u64 = 5;

pub(super) fn unavailable(reason: &str) -> String {
    format!(
        "### Game states (nightly long game)\n\n**Map unavailable**: the game was not played and no \
         state was saved ({reason}). `docs/geodata/workflow.md` says how to seed the map; the job \
         ends green.\n"
    )
}

fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / 1_048_576.0)
}

/// The first game minute a layer existed in any seat, from the timeline.
fn first(timeline: &[Minute], layer: impl Fn(&Minute) -> Layer) -> String {
    timeline
        .iter()
        .find(|minute| layer(minute).seats > 0)
        .map_or("never".to_owned(), |minute| {
            format!("game minute {}", minute.game_minute)
        })
}

fn layers(manifest: &Manifest) -> String {
    let timeline = &manifest.game.timeline;
    let mut out = String::from("\n**What the management layers did**\n\n");
    out.push_str(&format!(
        "First seen in any seat: Steward {}, General {}, Vassal {}.\n\n",
        first(timeline, |m| m.stewards),
        first(timeline, |m| m.generals),
        first(timeline, |m| m.vassals)
    ));
    out.push_str(
        "| game minute | wall s | units | seats alive | Stewards: seats, orders | Generals: seats, orders | Vassals: seats, orders |\n|---|---|---|---|---|---|---|\n",
    );
    let last = timeline.last().map(|minute| minute.game_minute);
    for minute in timeline
        .iter()
        .filter(|m| m.game_minute % EVERY == 0 || Some(m.game_minute) == last)
    {
        let cell = |layer: Layer| format!("{}, {}", layer.seats, grouped(layer.orders));
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} |\n",
            minute.game_minute,
            minute.wall_seconds,
            grouped(minute.units),
            minute.seats_alive,
            cell(minute.stewards),
            cell(minute.generals),
            cell(minute.vassals)
        ));
    }
    out
}

/// The job summary of a night.
pub(super) fn of(manifest: &Manifest, directory: &Path) -> String {
    let game = &manifest.game;
    let mut out = format!(
        "### Game states (nightly long game)\n\nMap {}, {} seats (every seat the Rust AI), seed {}, {} \
         workers: {} ticks played ({} game minutes) in {} wall minutes{}.\n\n",
        &manifest.map_hash[..8.min(manifest.map_hash.len())],
        game.seats,
        game.seed,
        game.workers,
        grouped(game.ticks_played),
        game.timeline.last().map_or(0, |minute| minute.game_minute),
        game.wall_seconds / 60,
        game.stopped
            .as_ref()
            .map_or(String::new(), |why| format!(", stopped early: {why}"))
    );
    out.push_str("**The states kept**\n\n");
    for entry in &manifest.entries {
        out.push_str(&format!(
            "- {}\n",
            entry
                .description
                .line(&format!("state-{}", entry.moment.name()), true)
        ));
        if let Some(check) = &entry.check {
            out.push_str(&format!(
                "  - loads, and replays the same at 1 and 4 workers over {} ticks (final hash {}); 50 ticks take {} ms at one worker, loading takes {:.1} s; {} on disk\n",
                check.ticks,
                &check.final_hash[..12.min(check.final_hash.len())],
                grouped(check.fifty_ticks_ms),
                check.load_seconds,
                mib(entry.bytes)
            ));
        }
    }
    for dropped in &manifest.dropped {
        out.push_str(&format!(
            "- state-{} is NOT kept: {}\n",
            dropped.moment.name(),
            dropped.why
        ));
    }
    if manifest.entries.is_empty() {
        out.push_str("- no state was kept, so no set is saved to the cache.\n");
    }
    out.push_str(&format!(
        "\n**The set**: cache key `{}`, {} in {} states (saves of the game's own format {}; a state \
         holds the units, buildings, economies and explored chunks of the match, the map's content \
         hash and the resource nodes that changed, no terrain and no map page). Files in `{}`: {}.\n",
        manifest.cache_key(),
        mib(manifest.bytes()),
        manifest.entries.len(),
        manifest.format.tag(),
        directory.display(),
        manifest
            .entries
            .iter()
            .map(|entry| format!("{} {}", entry.moment.name(), mib(entry.bytes)))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    out.push_str(&layers(manifest));
    out
}

/// Prints `text`, appends it to the job summary, and tells the workflow what to save.
pub(super) fn publish(text: &str, manifest: Option<&Manifest>) {
    eprintln!("\n{text}");
    if let Some(path) = variable("GITHUB_STEP_SUMMARY")
        && let Ok(mut file) = OpenOptions::new().append(true).open(path)
    {
        let _ = file.write_all(format!("{text}\n").as_bytes());
    }
    let saved = manifest.is_some_and(|manifest| !manifest.entries.is_empty());
    if let Some(path) = variable("GITHUB_OUTPUT")
        && let Ok(mut file) = OpenOptions::new().append(true).open(path)
    {
        let _ = writeln!(file, "saved={saved}");
        if let Some(manifest) = manifest.filter(|_| saved) {
            let _ = writeln!(file, "key={}", manifest.cache_key());
        }
    }
}
