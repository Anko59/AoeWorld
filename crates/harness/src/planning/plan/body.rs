//! The plan inside its Story's issue body (docs/plans/README.md): the text
//! between two markers under a `## Plan` heading, and its content hash.

pub(crate) const START: &str = "<!-- plan:start -->";
pub(crate) const END: &str = "<!-- plan:end -->";

/// The plan text between the markers, trimmed.
pub(crate) fn extract(body: &str) -> Option<String> {
    let start = body.find(START)? + START.len();
    let end = start + body[start..].find(END)?;
    Some(body[start..end].trim().to_owned())
}

/// `body` without its plan block and the `## Plan` heading above it.
pub(crate) fn without(body: &str) -> String {
    let (Some(start), Some(end)) = (body.find(START), body.find(END)) else {
        return body.trim().to_owned();
    };
    let head = body[..start].trim_end();
    let head = head.strip_suffix("## Plan").unwrap_or(head).trim_end();
    let tail = &body[(end + END.len()).max(start)..];
    format!("{head}\n{tail}").trim().to_owned()
}

/// `body` with `plan` as its plan block, appended or replacing the old one.
pub(crate) fn embed(body: &str, plan: &str) -> String {
    let rest = without(body);
    let sep = if rest.is_empty() { "" } else { "\n\n" };
    format!("{rest}{sep}## Plan\n\n{START}\n{}\n{END}\n", plan.trim())
}

/// The content hash a verdict records and `plan-passed` is checked against. Ticking the box of a
/// finished Task is not an edit of the plan.
pub(crate) fn hash(plan: &str) -> String {
    let plan = plan.replace("\r\n", "\n").replace("- [x] ", "- [ ] ");
    blake3::hash(plan.trim().as_bytes()).to_hex()[..16].to_owned()
}
