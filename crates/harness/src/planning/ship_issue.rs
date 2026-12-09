//! What `make ship` asks of the issue a change delivers (docs/planning.md#ship): the pull
//! request description says `Closes #N` only when merging finishes the issue (a Task, a Bug, a
//! Story with no open sub-issue) and `Refs #N` for a Goal, an untyped tracking issue or a Story
//! with open children (an untyped issue is only referenced: give it a type for the merge to close
//! it); a product change must name its issue or say why it has none.
use crate::lanes::{Lane, issue::Facts};

/// Whether merging the pull request finishes an issue with these facts.
pub(crate) fn finishes(facts: &Facts) -> bool {
    match facts.kind.as_str() {
        "Task" | "Bug" => true,
        "Story" => facts.children.0 == facts.children.1,
        _ => false,
    }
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
        Ok(facts) => finishes(&facts),
        Err(error) => {
            eprintln!("ship: #{number} unreadable ({error}); the description says `Refs`");
            false
        }
    }
}

/// The For AI note of a change with no issue, or the refusal: only the lanes that deliver product
/// (`standard`, which also covers small-fix and follow-up) need `SHIP_ISSUE`.
pub(crate) fn judge(
    lane: Lane,
    issue: Option<u64>,
    none: Option<&str>,
) -> Result<Option<String>, String> {
    if issue.is_some() {
        return Ok(None);
    }
    if let Some(reason) = none {
        return Ok(Some(format!("No issue (SHIP_ISSUE=none): {reason}")));
    }
    if matches!(lane, Lane::Standard | Lane::SmallFix | Lane::FollowUp) {
        return Err(
            "ship: name the issue this delivers: SHIP_ISSUE=N (or SHIP_ISSUE=none:<reason>)".into(),
        );
    }
    Ok(None)
}

/// The note for an issue-less or issue-naming change: a revert branch needs none, a lane that
/// cannot be decided refuses (it would not ship anyway), the rest is [`judge`].
pub(crate) fn require(
    revert: bool,
    lane: Result<Lane, String>,
    issue: Option<u64>,
    none: Option<&str>,
) -> Result<Vec<String>, String> {
    if issue.is_some() || none.is_some() {
        return Ok(judge(Lane::Standard, issue, none)?.into_iter().collect());
    }
    if revert {
        return Ok(Vec::new());
    }
    let lane = lane
        .map_err(|e| format!("ship: the lane is unknown ({e}), so SHIP_ISSUE cannot be waived"))?;
    Ok(judge(lane, None, None)?.into_iter().collect())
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
    let lane = || {
        let (_, merge_base) =
            crate::ship::git::base(root, &options.base, false).map_err(|e| e.to_string())?;
        crate::lanes::of_commit(root, branch, &merge_base, "HEAD", None).map(|d| d.lane)
    };
    let needs_lane = contributor.issue.is_none() && contributor.no_issue.is_none();
    require(
        crate::lanes::revert::number(branch).is_some(),
        if needs_lane {
            lane()
        } else {
            Ok(Lane::Standard)
        },
        contributor.issue,
        contributor.no_issue.as_deref(),
    )
}
