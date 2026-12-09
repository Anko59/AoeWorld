//! The deterministic check a plan must pass before the reviewers read it.

/// The longest a plan may be: plans are short because they are read.
pub(crate) const MAX_LINES: usize = 150;

/// The sections every plan fills, in order.
pub(crate) const SECTIONS: [&str; 8] = [
    "The owner's words",
    "What the owner will notice",
    "Success measure",
    "Design",
    "Alternatives rejected",
    "Risks",
    "Tasks",
    "Out of scope",
];

/// The Story number a plan file name starts with.
pub(crate) fn story_of(file: &str) -> Option<u64> {
    let name = file.rsplit('/').next()?;
    name.strip_suffix(".md")?.split('-').next()?.parse().ok()
}

/// `text` without its HTML comments (the template's hints).
pub(crate) fn without_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => rest = &rest[start + end + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// The text under `## <name>` up to the next `## `, comments removed.
pub(crate) fn section(text: &str, name: &str) -> Option<String> {
    let text = without_comments(text);
    let mut found = false;
    let mut body = Vec::new();
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            if found {
                break;
            }
            found = heading.trim() == name;
        } else if found {
            body.push(line);
        }
    }
    found.then(|| body.join("\n").trim().to_owned())
}

/// What is wrong with a plan before any reviewer reads it.
pub(crate) fn check(text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let lines = text.lines().count();
    if lines > MAX_LINES {
        problems.push(format!("{lines} lines: a plan is at most {MAX_LINES}"));
    }
    if text.contains("{{") {
        problems.push("an unfilled {{placeholder}} is left".to_owned());
    }
    for name in SECTIONS {
        match section(text, name) {
            None => problems.push(format!("the section `## {name}` is missing")),
            Some(body) if body.is_empty() => {
                problems.push(format!("the section `## {name}` is empty"))
            }
            Some(_) => {}
        }
    }
    if section(text, "Tasks").is_some_and(|t| t.contains("Task title (S)")) {
        problems.push("the Tasks still hold the template's example".to_owned());
    }
    for line in without_comments(text).lines() {
        if let Some(rest) = line.strip_prefix("## Decision") {
            let dated = rest
                .trim_start()
                .split_once(": ")
                .is_some_and(|(date, name)| !name.trim().is_empty() && is_date(date));
            if !dated {
                problems.push(format!("`{line}` is not `## Decision YYYY-MM-DD: <name>`"));
            }
        }
    }
    problems
}

fn is_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    matches!(parts.as_slice(), [y, m, d]
        if y.len() == 4 && m.len() == 2 && d.len() == 2
            && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit())))
}
