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
/// message must never close unnamed issues.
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
