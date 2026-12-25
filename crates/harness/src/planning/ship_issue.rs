//! What `make ship` asks of the issue a change delivers (docs/planning.md#ship): the pull
//! request description says `Closes #N` only when merging finishes the issue (a Task, a Bug or a
//! Story with no open sub-issue, and no unticked box in its body) and `Refs #N` for a Goal, an
//! untyped tracking issue or an issue with work left (an untyped issue is only referenced: give it a type for the merge to close
//! it); a product change must name its issue or say why it has none.
use crate::lanes::issue::Facts;

/// Whether merging the pull request finishes an issue with these facts.
pub(crate) fn finishes(facts: &Facts) -> bool {
    let done = facts.children.0 == facts.children.1 && !facts.open_boxes;
    done && matches!(facts.kind.as_str(), "Task" | "Bug" | "Story")
}

/// `Closes` or not for the issue `contributor` names, from one read of it. An issue GitHub cannot
/// answer for is only referenced: a wrongly closed epic costs more than a task left open.
pub(crate) fn closes(
    root: &std::path::Path,
    contributor: Option<&crate::ship::Contributor>,
) -> bool {
    let Some(number) = contributor.and_then(|c| c.issue) else {
        return false;
    };
    match crate::lanes::issue::of_issue(root, number) {
        Ok(facts) => {
            if facts.open_boxes {
                eprintln!(
                    "ship: #{number} has unticked boxes: the merge leaves it open. Tick what this change delivers, with its proof"
                );
            }
            finishes(&facts)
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
) -> Result<Vec<String>, String> {
    let Some(contributor) = options.contributor.as_deref().filter(|_| !options.no_pr) else {
        return Ok(Vec::new());
    };
    if let Some(number) = contributor.issue {
        named(number, crate::lanes::issue::of_issue(root, number))?;
    }
    let (_, merge_base) =
        crate::ship::git::base(root, &options.base, false).map_err(|e| e.to_string())?;
    let product = crate::lanes::product_path(root, &merge_base, "HEAD")
        .map_err(|e| format!("ship: the change's game-code paths are unknown ({e})"))?;
    judge(
        crate::lanes::revert::number(branch).is_some(),
        product.as_deref(),
        contributor.issue,
        contributor.no_issue.as_deref(),
    )
}

/// `SHIP_ISSUE=N` must name an open issue: a typo or a closed issue is refused before any gate.
pub(crate) fn named(number: u64, read: Result<Facts, String>) -> Result<(), String> {
    match read {
        Ok(facts) if facts.open => Ok(()),
        Ok(_) => Err(format!(
            "ship: SHIP_ISSUE={number} names a closed issue; name the open issue this change delivers"
        )),
        Err(error) => Err(format!(
            "ship: SHIP_ISSUE={number} is not a readable issue ({error}); check the number"
        )),
    }
}
