//! `changes.html`: every merged pull request, newest first, with its why, its
//! what and its videos, for a phone (docs/site.md#what-changed). The
//! page holds the newest entries; the others are fragments of [`PART`]
//! entries that its script loads as they are needed. All HTML is made here.
pub(crate) mod notes;
pub(crate) mod stills;
#[cfg(test)]
mod tests;
pub(crate) mod text;

use super::store::Row;
use crate::ci_report::{calendar, format::escape};
use serde_json::Value;
use std::{collections::BTreeSet, fmt::Write, fs, path::Path};

pub(crate) const NAME: &str = "changes.html";
/// The page's own files beside it, under `changes/`.
pub(crate) const FILES: [(&str, &str); 2] = [
    ("changes/style.css", include_str!("page/style.css")),
    ("changes/app.js", include_str!("page/app.js")),
];
/// Entries in the page itself, and in each fragment.
const FIRST: usize = 12;
const PART: usize = 100;

/// Whether `relative` is a fragment (`changes/<n>.html`) or a still picture of the page.
pub(crate) fn allowed(relative: &str) -> bool {
    let part = relative
        .strip_prefix("changes/")
        .and_then(|name| name.strip_suffix(".html"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    part || still(relative).is_some()
}

/// The attachment a still picture of the site (`stills/<id>.webp`) belongs to.
pub(crate) fn still(relative: &str) -> Option<&str> {
    relative
        .strip_prefix("stills/")?
        .strip_suffix(".webp")
        .filter(|id| text::is_id(id))
}

fn field<'a>(row: &'a Row, name: &str) -> &'a str {
    row.get(name).and_then(Value::as_str).unwrap_or("")
}

/// A title without the `fix(web):` that some tools put in front, and without
/// the numbers of its issues (`(#12)`) behind.
fn title(row: &Row) -> String {
    const KINDS: [&str; 8] = [
        "build", "chore", "ci", "docs", "feat", "fix", "perf", "refactor",
    ];
    let mut full = field(row, "title").trim();
    while let Some((words, number)) = full.strip_suffix(')').and_then(|t| t.rsplit_once(" (#"))
        && number.bytes().all(|b| b.is_ascii_digit())
    {
        full = words;
    }
    let Some((kind, words)) = full.split_once(": ") else {
        return full.to_owned();
    };
    if !KINDS.contains(&kind.split('(').next().unwrap_or("")) {
        return full.to_owned();
    }
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

fn media(row: &Row, stills: &BTreeSet<String>) -> String {
    let mut html = String::new();
    for item in row
        .get("media")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let word = |name: &str| item.get(name).and_then(Value::as_str).unwrap_or("");
        let id = word("id");
        if !text::is_id(id) {
            continue;
        }
        let source = format!("{}{id}", text::STORE);
        let caption = escape(word("caption"));
        html.push_str(r#"<div class="film">"#);
        if item.get("picture").and_then(Value::as_bool) == Some(true) {
            let _ = write!(
                html,
                r#"<a href="{source}"><img src="{source}" alt="{caption}" loading="lazy"></a>"#
            );
        } else {
            let poster = if stills.contains(id) {
                format!(r#" poster="stills/{id}.webp""#)
            } else {
                String::new()
            };
            let _ = write!(
                html,
                r#"<video controls playsinline preload="none"{poster} src="{source}"></video>"#
            );
        }
        if !caption.is_empty() {
            let _ = write!(html, "<small>{caption}</small>");
        }
        html.push_str("</div>");
    }
    html
}

/// A part with its name in front of its first words.
fn named(name: &str, words: &str) -> String {
    match words.strip_prefix("<p>") {
        Some(rest) => format!("<p><b>{name}</b> {rest}"),
        None if words.is_empty() => String::new(),
        None => format!("<p><b>{name}</b></p>{words}"),
    }
}

/// One pull request. `stills` names the videos that have a picture.
pub(crate) fn entry(row: &Row, stills: &BTreeSet<String>) -> String {
    let number = row.get("number").and_then(Value::as_u64).unwrap_or(0);
    let merged = escape(field(row, "merged_at"));
    let game = field(row, "area") == "game";
    let (area, place) = if game {
        ("game", "Game")
    } else {
        ("tools", "Tools and tests")
    };
    let story = text::story(field(row, "text"));
    let media = media(row, stills);
    let film = if !media.is_empty() { " data-film" } else { "" };
    format!(
        r#"<article class="entry" id="pr-{number}" data-area="{area}"{film}><h3>{}</h3><small><a href="https://github.com/Anko59/AoeWorld/pull/{number}">#{number}</a> <time datetime="{merged}">{}</time> {place}</small>{media}{}{}{}</article>"#,
        escape(&title(row)),
        merged.get(11..16).unwrap_or(""),
        named("What", &story.what),
        if story.why.is_empty() {
            String::new()
        } else {
            format!("<details><summary>Why</summary>{}</details>", story.why)
        },
        story.other,
    )
}

/// The newest entries under their days; the script puts the days in the reader's own time.
fn first(rows: &[Row], stills: &BTreeSet<String>) -> String {
    let mut html = String::new();
    let mut day = "";
    for row in rows.iter().rev().take(FIRST) {
        let own = calendar::day(field(row, "merged_at"));
        if own != day {
            let _ = write!(html, r#"<h2 class="day">{}</h2>"#, escape(own));
            day = own;
        }
        html.push_str(&entry(row, stills));
    }
    html
}

/// The body of the page. Fragments count from the oldest entry, so a merge changes the newest one only.
pub(crate) fn body(rows: &[Row], stills: &BTreeSet<String>) -> String {
    format!(
        r#"<link rel="stylesheet" href="changes/style.css">
<form class="controls" id="find" role="search">
<input id="words" type="search" placeholder="Search" aria-label="Search the changes" autocomplete="off">
<select id="area" aria-label="Kind of change"><option value="">All changes</option><option value="game">The game</option><option value="tools">Tools and tests</option></select>
<label class="switch"><input type="checkbox" id="film"> With a film or picture</label>
</form>
<p id="state" class="note" role="status">{} merged pull requests, newest first</p>
<div id="entries" data-parts="{}">{}</div>
<button id="more" class="more" type="button">Show more</button>
<script type="module" src="changes/app.js"></script>"#,
        rows.len(),
        rows.len().div_ceil(PART),
        first(rows, stills)
    )
}

/// The still pictures the history holds.
pub(crate) fn stored(data: &Path) -> BTreeSet<String> {
    let entries = fs::read_dir(data.join("data/stills")).into_iter().flatten();
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            still(&format!("stills/{name}")).map(str::to_owned)
        })
        .collect()
}

/// Writes everything of the page but the page itself into `out`.
pub(crate) fn write(
    rows: &[Row],
    stills: &BTreeSet<String>,
    data: &Path,
    out: &Path,
) -> std::io::Result<()> {
    fs::create_dir_all(out.join("changes"))?;
    fs::create_dir_all(out.join("stills"))?;
    for (file, text) in FILES {
        fs::write(out.join(file), text)?;
    }
    for (index, part) in rows.chunks(PART).enumerate() {
        let html: String = part.iter().rev().map(|row| entry(row, stills)).collect();
        fs::write(out.join(format!("changes/{index}.html")), html)?;
    }
    for id in stills {
        let file = format!("stills/{id}.webp");
        fs::copy(data.join("data").join(&file), out.join(&file))?;
    }
    Ok(())
}
