//! `make roadmap-migrate` (docs/planning.md#migration): the dry run of moving
//! `docs/roadmap.md` and `docs/roadmap/*.md` onto the issue tree. It reads the
//! files and creates nothing: it writes `.cache/planning/migration.md` with
//! the goals it proposes, one story per open row or playtest item (parent,
//! status, source, area, milestone, the owner's words), what it leaves out
//! and why, and what happens to each label of today's open issues. Applying
//! it is another command, run only on the owner's word.
use crate::roadmap::table::{self, Status};
use std::collections::BTreeMap;

/// The goal a file or a playtest heading falls under, and its Area value.
/// Goals are the owner's: these are candidates for him to rename or merge.
const GOALS: [(&str, &str, &str); 8] = [
    (
        "scale",
        "R1 and beyond: real time on the owner's games",
        "scale",
    ),
    (
        "caps",
        "R1 and beyond: real time on the owner's games",
        "scale",
    ),
    (
        "movement",
        "Movement that finds its way at scale",
        "movement",
    ),
    ("gameplay", "Gameplay and content of AoE2 DE", ""),
    ("ai", "AI opponents worth playing", "ai"),
    (
        "hierarchy",
        "The hierarchy: offices that play the land",
        "hierarchy",
    ),
    ("ui", "An interface the owner can play with", "interface"),
    ("map", "Real places as maps", "map"),
];
const HARNESS: (&str, &str) = ("Agents that ship safely and fast", "harness");

/// One issue the migration would open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Proposed {
    pub(crate) title: String,
    pub(crate) goal: String,
    pub(crate) status: &'static str,
    pub(crate) source: &'static str,
    pub(crate) area: String,
    pub(crate) milestone: Option<String>,
    pub(crate) branch: Option<String>,
    pub(crate) origin: String,
    pub(crate) words: String,
}

fn goal_of(file: &str) -> (String, String) {
    if file == "harness" {
        return (HARNESS.0.into(), HARNESS.1.into());
    }
    GOALS.iter().find(|(f, ..)| *f == file).map_or(
        (
            format!("(goal for {file}: the owner decides)"),
            String::new(),
        ),
        |(_, g, a)| ((*g).into(), (*a).into()),
    )
}

/// The tree status of a roadmap status.
fn status_of(status: Status) -> &'static str {
    match status {
        Status::InFlight => "In progress",
        Status::Partial => "Todo",
        _ => "Backlog",
    }
}

/// The branch a status cell or a line names in backticks (`area/name`).
fn branch_in(text: &str) -> Option<String> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .find(|t| t.contains('/') && !t.contains(' ') && !t.contains('.'))
        .map(str::to_owned)
}

fn shorten(text: &str, limit: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= limit {
        return flat;
    }
    format!("{}…", flat.chars().take(limit).collect::<String>())
}

/// The open rows of one area file.
pub(crate) fn area_rows(file: &str, text: &str) -> Vec<Proposed> {
    let (goal, area) = goal_of(file);
    table::parse(file, text)
        .into_iter()
        .filter(|row| row.status.is_open())
        .map(|row| Proposed {
            title: shorten(&row.item, 120),
            goal: goal.clone(),
            status: status_of(row.status),
            source: "owner-ask",
            area: area.clone(),
            milestone: None,
            branch: branch_in(&row.evidence).or_else(|| branch_in(&row.next)),
            origin: format!("docs/roadmap/{file}.md:{}", row.line),
            words: shorten(&format!("{} Next: {}", row.evidence, row.next), 400),
        })
        .collect()
}

/// The goal file a playtest heading falls under, if one fits.
fn heading_goal(heading: &str) -> Option<&'static str> {
    let h = heading.to_ascii_lowercase();
    [
        (["render", "view", "occlusion"], "ui"),
        (["interface", "menu", "ui "], "ui"),
        (["movement", "combat", "economy"], "gameplay"),
        (["gameplay", "save", "visual"], "gameplay"),
        (["map", "naming", "geodata"], "map"),
    ]
    .iter()
    .find(|(words, _)| words.iter().any(|w| h.contains(w)))
    .map(|(_, file)| *file)
}

/// The first status word an item's text carries, wherever it stands.
fn status_word(text: &str) -> Option<&'static str> {
    const WORDS: [&str; 7] = [
        "PARTLY DONE",
        "PARTIAL",
        "IN FLIGHT",
        "DONE",
        "DROPPED",
        "SUPERSEDED",
        "PLANNED",
    ];
    WORDS
        .iter()
        .filter_map(|w| {
            text.match_indices(w)
                .find(|(i, _)| {
                    let before = text[..*i].chars().next_back();
                    let after = text[i + w.len()..].chars().next();
                    !before.is_some_and(|c| c.is_ascii_uppercase())
                        && !after.is_some_and(|c| c.is_ascii_uppercase())
                })
                .map(|(i, _)| (i, *w))
        })
        .min_by_key(|(i, w)| (*i, usize::MAX - w.len()))
        .map(|(_, w)| w)
}

/// Whether an item's text says it is finished.
fn closed(text: &str) -> bool {
    matches!(status_word(text), Some("DONE" | "DROPPED" | "SUPERSEDED"))
}

fn tree_status(text: &str) -> &'static str {
    match status_word(text) {
        Some("IN FLIGHT") => "In progress",
        Some("PARTIAL" | "PARTLY DONE") => "Todo",
        _ => "Backlog",
    }
}

/// Whether a decision's title says the owner settled it ("decided 11-25",
/// "target set 11-25").
fn settled(title: &str) -> bool {
    let title = title.to_lowercase();
    title.contains("decided") || title.contains("target set")
}

/// The title and the text after it of a numbered or bulleted item: the bold
/// title when there is one, else the item's first sentence. Only items at the
/// start of the line count, so nested bullets stay part of their parent.
fn item_parts(line: &str) -> Option<(String, String)> {
    let numbered = line
        .split_once(". ")
        .filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    let after = numbered
        .map(|(_, a)| a)
        .or_else(|| line.strip_prefix("- "))?;
    if let Some((title, rest)) = after.strip_prefix("**").and_then(|a| a.split_once("**")) {
        return Some((title.to_owned(), rest.to_owned()));
    }
    let quoted = |i: usize| after[..i].matches('"').count() % 2 == 1;
    let end = [". ", ": ", " `"]
        .iter()
        .filter_map(|s| after.match_indices(s).map(|(i, _)| i).find(|i| !quoted(*i)))
        .min()
        .unwrap_or(after.len());
    Some((after[..end].to_owned(), after[end..].to_owned()))
}

/// The goal of a story no candidate goal fits.
const UNPLACED: &str = "(no goal fits: the orchestrator places it)";

/// What `docs/roadmap.md` holds besides its playtest asks, left out.
pub(crate) struct Left {
    pub(crate) section: String,
    pub(crate) lines: usize,
    pub(crate) why: &'static str,
}

/// The open playtest items and decisions of `docs/roadmap.md`, and the
/// sections left out.
pub(crate) fn main_file(text: &str) -> (Vec<Proposed>, Vec<Left>) {
    let mut proposed = Vec::new();
    let mut left: Vec<Left> = Vec::new();
    let (mut section, mut heading) = (String::new(), String::new());
    let mut lines = text.lines().enumerate().peekable();
    while let Some((index, line)) = lines.next() {
        if let Some(title) = line.strip_prefix("## ") {
            section = title.to_owned();
            heading.clear();
            let why = if title.starts_with("Owner playtest")
                || title.starts_with("Decisions")
                || title.starts_with("Owner asks")
            {
                None
            } else if title.starts_with("Merges") {
                Some("a merge journal: the merges are in git history and on the site")
            } else {
                Some(
                    "notes on the file itself (how to keep it, its own reconciliations): replaced by docs/planning.md and git history",
                )
            };
            if let Some(why) = why {
                let count = text
                    .lines()
                    .skip(index + 1)
                    .take_while(|l| !l.starts_with("## "))
                    .count();
                left.push(Left {
                    section: title.to_owned(),
                    lines: count,
                    why,
                });
            }
            continue;
        }
        if let Some(h) = line.strip_prefix("### ") {
            heading = h.to_owned();
            continue;
        }
        if section.is_empty() || left.last().is_some_and(|l| l.section == section) {
            continue;
        }
        let Some((title, rest)) = item_parts(line) else {
            continue;
        };
        let title = title.as_str();
        let mut words = rest;
        while let Some((_, next)) = lines.peek() {
            if next.starts_with("   ")
                || next.starts_with("  ") && !next.trim_start().starts_with("- ")
            {
                words.push(' ');
                words.push_str(next.trim());
                lines.next();
            } else {
                break;
            }
        }
        if section.starts_with("Decisions") && settled(title) || closed(&format!("{title} {words}"))
        {
            continue;
        }
        let file = if section.starts_with("Decisions") {
            Some("scale")
        } else {
            heading_goal(&heading)
        };
        let (goal, area) = file.map_or((UNPLACED.to_owned(), String::new()), goal_of);
        let playtest = section
            .strip_prefix("Owner playtest ")
            .and_then(|s| s.split(':').next())
            .map(|d| format!("Playtest {d}"));
        proposed.push(Proposed {
            title: shorten(title.trim_end_matches('.'), 120),
            goal,
            status: if status_word(&format!("{title} {words}")).is_some() {
                tree_status(&format!("{title} {words}"))
            } else {
                tree_status(&heading)
            },
            source: if playtest.is_some() {
                "playtest"
            } else {
                "owner-ask"
            },
            area,
            milestone: playtest,
            branch: branch_in(&words).or_else(|| branch_in(&heading)),
            origin: format!("docs/roadmap.md:{}", index + 1),
            words: shorten(&words, 400),
        });
    }
    (proposed, left)
}

/// What happens to each label of today's open issues.
pub(crate) const LABELS: [(&str, &str); 14] = [
    ("area:benchmark", "Area scale; label removed once set"),
    ("area:ci", "Area ci; label removed once set"),
    (
        "area:client",
        "Area interface (or rendering when the issue is about drawing); label removed once set",
    ),
    (
        "area:e2e",
        "Area ci, and the label stays: the flaky-test filing and the quarantine lane key on it",
    ),
    ("area:geodata", "Area map; label removed once set"),
    ("area:harness", "Area harness; label removed once set"),
    ("area:map", "Area map; label removed once set"),
    ("area:rendering", "Area rendering; label removed once set"),
    ("area:simulation", "Area simulation; label removed once set"),
    (
        "area:steward",
        "Area economy (the Steward runs the economy); label removed once set",
    ),
    ("priority:critical", "Priority P0; label removed once set"),
    ("priority:high", "Priority P1; label removed once set"),
    ("priority:medium", "Priority P2; label removed once set"),
    ("priority:low", "Priority P3; label removed once set"),
];

/// The report, in Markdown.
pub(crate) fn report(
    proposed: &[Proposed],
    left: &[Left],
    labels: &BTreeMap<String, usize>,
    open: usize,
) -> String {
    let mut goals: BTreeMap<&str, Vec<&Proposed>> = BTreeMap::new();
    for p in proposed {
        goals.entry(p.goal.as_str()).or_default().push(p);
    }
    let unplaced = proposed.iter().filter(|p| p.goal == UNPLACED).count();
    let mut out = format!(
        "# Roadmap migration: dry run\n\nNothing was created. {} stories under {} goals ({unplaced} for the orchestrator to place); {} open issues today.\n\n## Goals and stories\n",
        proposed.len(),
        goals.keys().filter(|g| **g != UNPLACED).count(),
        open
    );
    for (goal, stories) in &goals {
        out.push_str(&format!("\n### Goal: {goal} ({} stories)\n\n| status | story | area | source | milestone | branch | from |\n|---|---|---|---|---|---|---|\n", stories.len()));
        for s in stories {
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} |\n",
                s.status,
                s.title.replace('|', "/"),
                if s.area.is_empty() { "?" } else { &s.area },
                s.source,
                s.milestone.as_deref().unwrap_or(""),
                s.branch
                    .as_deref()
                    .map(|b| format!("`{b}`"))
                    .unwrap_or_default(),
                s.origin
            ));
        }
    }
    out.push_str("\nEach story's body keeps the owner's words and evidence from its row, and links the row in the tagged last version of the files (`roadmap-final`).\n\n## Left out\n\n- Done, dropped and superseded rows: they stay in git history under the tag `roadmap-final`.\n- `docs/roadmap/rules.md`: standing rules, not plans; they move to `docs/rules.md` and AGENTS.md.\n");
    for l in left {
        out.push_str(&format!(
            "- `docs/roadmap.md`, section \"{}\" ({} lines): {}.\n",
            l.section, l.lines, l.why
        ));
    }
    out.push_str(
        "\n## Labels of today's open issues\n\n| label | open issues | becomes |\n|---|---|---|\n",
    );
    for (label, fate) in LABELS {
        out.push_str(&format!(
            "| `{label}` | {} | {fate} |\n",
            labels.get(label).copied().unwrap_or(0)
        ));
    }
    let others: Vec<String> = labels
        .iter()
        .filter(|(l, _)| !LABELS.iter().any(|(k, _)| k == l))
        .map(|(l, n)| format!("`{l}` ({n})"))
        .collect();
    out.push_str(&format!(
        "\nOther labels stay as they are: {}.\n",
        if others.is_empty() {
            "none".into()
        } else {
            others.join(", ")
        }
    ));
    out
}

/// `make roadmap-migrate`: the dry run, written to `.cache/planning/migration.md`.
pub(crate) fn command(root: &std::path::Path) -> Result<(), String> {
    let read = |path: &std::path::Path| {
        std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let mut proposed = Vec::new();
    let directory = root.join("docs/roadmap");
    let mut files: Vec<String> = std::fs::read_dir(&directory)
        .map_err(|e| format!("{}: {e}", directory.display()))?
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_str()?
                .strip_suffix(".md")
                .map(str::to_owned)
        })
        .filter(|f| f != "rules")
        .collect();
    files.sort();
    for file in &files {
        proposed.extend(area_rows(
            file,
            &read(&directory.join(format!("{file}.md")))?,
        ));
    }
    let (playtest, left) = main_file(&read(&root.join("docs/roadmap.md"))?);
    proposed.extend(playtest);
    let issues = super::tree::load(root, true)?;
    let mut labels: BTreeMap<String, usize> = BTreeMap::new();
    for issue in &issues {
        for label in &issue.labels {
            *labels.entry(label.clone()).or_default() += 1;
        }
    }
    let text = report(&proposed, &left, &labels, issues.len());
    let out = root.join(".cache/planning/migration.md");
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&out, text).map_err(|e| e.to_string())?;
    println!(
        "roadmap-migrate: dry run, nothing created: {} stories from {} files and docs/roadmap.md; report {}",
        proposed.len(),
        files.len(),
        out.display()
    );
    Ok(())
}
