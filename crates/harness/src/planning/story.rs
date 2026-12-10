//! `make story` (docs/planning.md#story): files a Story under a Goal. The
//! document is `make issue`'s (title line, header lines, blank line, body)
//! with `parent: #N` (a Goal), `area:` and `source:` lines required and
//! `priority:` optional; the type is Story and the status Backlog. Filing is
//! `make issue`'s, so running the same document again finds the open issue and
//! places it again (`type: Experiment` files an Experiment the same way, under a
//! Goal or a Story, docs/planning.md#experiments), and a parent that is not a Goal is refused before anything
//! is opened.
use super::link::{self, Placement};
use std::io::Read;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The `make issue` document of a story document, or why it is not one.
pub(crate) fn document(input: &str) -> Result<String> {
    let (_, placement) = link::split(input)?;
    check(&placement)?;
    let Some((title, rest)) = input.split_once('\n') else {
        return Err("a story needs a header (parent, area, source) and a body".into());
    };
    let mut added = String::new();
    if placement.kind.is_none() {
        added.push_str("type: Story\n");
    }
    if placement.status.is_none() {
        added.push_str("status: Backlog\n");
    }
    Ok(format!("{title}\n{added}{rest}"))
}

fn check(placement: &Placement) -> Result<()> {
    if placement
        .kind
        .as_deref()
        .is_some_and(|k| !matches!(k, "Story" | "Experiment"))
    {
        return Err(
            "make story files a Story (or `type: Experiment`): drop or change the type line".into(),
        );
    }
    if placement.parent.is_none() {
        return Err("a story hangs under a goal: add `parent: #N` (a Goal)".into());
    }
    for field in ["Area", "Source"] {
        if !placement.fields.iter().any(|(f, _)| f == field) {
            return Err(format!(
                "a story needs `{}:` (see docs/planning.md#story)",
                field.to_ascii_lowercase()
            ));
        }
    }
    Ok(())
}

/// `make story`: the document on standard input.
pub(crate) fn command(
    root: &std::path::Path,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    std::io::stdin().lock().read_to_string(&mut input)?;
    let document = document(&input)?;
    crate::ship::file_issue(root, &document)?;
    Ok(())
}
