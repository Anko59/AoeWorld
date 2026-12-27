//! What `make ship` asks of the issue a change delivers (docs/planning.md#ship): the pull
//! request description says `Closes #N` only when merging finishes the issue (a Task, a Bug or a
//! Story with no open sub-issue, and no unticked box in its body) and `Refs #N` for a Goal, an
//! untyped tracking issue or an issue with work left (an untyped issue is only referenced: give it a type for the merge to close
//! it), and for an issue the author keeps open with a line `Refs #N` in `SHIP_BODY`; a product change
//! must name its issue or say why it has none.
use crate::lanes::issue::Facts;

/// Whether merging the pull request finishes an issue with these facts.
pub(crate) fn finishes(facts: &Facts) -> bool {
    let done = facts.children.0 == facts.children.1 && !facts.open_boxes;
    done && matches!(facts.kind.as_str(), "Task" | "Bug" | "Story")
}

/// Preserve the author's order. A mistake in any entry refuses the entire list.
pub(crate) fn numbers(text: &str) -> Result<Vec<u64>, String> {
    let mut numbers = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for field in text.split(',').map(str::trim) {
        let raw = field.strip_prefix('#').unwrap_or(field);
        let n = raw
            .parse::<u64>()
            .ok()
            .filter(|&n| n > 0 && !raw.starts_with('+'))
            .ok_or_else(|| {
                format!("SHIP_ISSUE={text}: give positive issue numbers separated by commas")
            })?;
        if !seen.insert(n) {
            return Err(format!("SHIP_ISSUE repeats #{n}"));
        }
        numbers.push(n);
    }
    Ok(numbers)
}

/// Handwritten closing keywords in the title, rendered description or squash
/// message must never override the final issue check, even for a named Goal.
pub(crate) fn references(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(|c: char| c.is_ascii_alphabetic()) {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let word = &rest[..end];
        rest = &rest[end..];
        let verb = matches!(
            word.to_ascii_lowercase().as_str(),
            "close"
                | "closes"
                | "closed"
                | "fix"
                | "fixes"
                | "fixed"
                | "resolve"
                | "resolves"
                | "resolved"
        );
        let link = || {
            let token = rest
                .trim_start_matches([':', '*', ' '])
                .split_whitespace()
                .next()
                .unwrap_or("");
            ["#", "/issues/"].iter().any(|&part| {
                token
                    .split_once(part)
                    .is_some_and(|(_, n)| n.starts_with(|c: char| c.is_ascii_digit()))
            })
        };
        out.push_str(if verb && link() { "See" } else { word });
    }
    out.push_str(rest);
    out
}

/// Whether the merge closes issue `number`: it is finished, and the author's `SHIP_BODY` has no line that
/// says `Refs #N` and nothing else. Always asked of the file itself: the description drops text outside its sections.
pub(crate) fn will_close(number: u64, facts: &Facts, body: &str) -> bool {
    let line = format!("Refs #{number}");
    let kept_open = body.lines().any(|l| l.trim().eq_ignore_ascii_case(&line));
    facts.open && finishes(facts) && !kept_open
}

/// Said before the gates: the merge will close this issue, and how to keep it open.
pub(crate) fn warning(number: u64, facts: &Facts, body: &str) -> Option<String> {
    will_close(number, facts, body).then(|| {
        format!(
            "ship: the merge will close #{number}. If work is left on it, add the line `Refs #{number}` to SHIP_BODY and ship again"
        )
    })
}

/// An issue GitHub cannot answer for is only referenced.
pub(crate) fn closes(root: &std::path::Path, number: u64, body: &str) -> bool {
    match crate::lanes::issue::of_issue(root, number) {
        Ok(facts) => {
            if facts.open_boxes {
                eprintln!(
                    "ship: #{number} has unticked boxes: the merge leaves it open. Tick what this change delivers, with its proof"
                );
            }
            will_close(number, &facts, body)
        }
        Err(error) => {
            eprintln!("ship: #{number} unreadable ({error}); the description says `Refs`");
            false
        }
    }
}

/// The For AI note of a change with no issue, or the refusal. `product` is the first game-code
/// path of the change ([`crate::lanes::product_path`]): game code ships for an issue of the
/// roadmap, never on a free-text waiver; a change with none (harness, docs, a bump) may say
/// `SHIP_ISSUE=none:<reason>` or nothing. A revert branch needs no issue.
pub(crate) fn judge(
    revert: bool,
    product: Option<&str>,
    issue: Option<u64>,
    none: Option<&str>,
) -> Result<Vec<String>, String> {
    if issue.is_some() || revert {
        return Ok(Vec::new());
    }
    if let Some(path) = product {
        return Err(format!(
            "ship: the change edits {path}, game code, which ships for an issue of the roadmap{}: \
             a Task or a Bug (`make issue` with `type: Bug`), then SHIP_ISSUE=N",
            if none.is_some() {
                ", so SHIP_ISSUE=none is refused"
            } else {
                ""
            }
        ));
    }
    Ok(none
        .map(|reason| format!("No issue (SHIP_ISSUE=none): {reason}"))
        .into_iter()
        .collect())
}

/// The note for the pull request, or the refusal, before any gate runs.
pub(crate) fn notes(
    root: &std::path::Path,
    options: &crate::ship::Options,
    branch: &str,
    body: &Option<String>,
) -> Result<Vec<String>, String> {
    let Some(contributor) = options.contributor.as_deref().filter(|_| !options.no_pr) else {
        return Ok(Vec::new());
    };
    for &number in &contributor.issues {
        let facts = named(number, crate::lanes::issue::of_issue(root, number))?;
        if let Some(said) = body.as_deref().and_then(|b| warning(number, &facts, b)) {
            eprintln!("{said}");
        }
    }
    let (_, merge_base) =
        crate::ship::git::base(root, &options.base, false).map_err(|e| e.to_string())?;
    let product = crate::lanes::product_path(root, &merge_base, "HEAD")
        .map_err(|e| format!("ship: the change's game-code paths are unknown ({e})"))?;
    judge(
        crate::lanes::revert::number(branch).is_some(),
        product.as_deref(),
        contributor.issues.first().copied(),
        contributor.no_issue.as_deref(),
    )
}

/// `SHIP_ISSUE=N` must name an open issue: a typo or a closed issue is refused before any gate.
pub(crate) fn named(number: u64, read: Result<Facts, String>) -> Result<Facts, String> {
    match read {
        Ok(facts) if facts.open => Ok(facts),
        Ok(_) => Err(format!(
            "ship: SHIP_ISSUE={number} names a closed issue; name the open issue this change delivers"
        )),
        Err(error) => Err(format!(
            "ship: SHIP_ISSUE={number} is not a readable issue ({error}); check the number"
        )),
    }
}
