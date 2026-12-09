//! The plan of a Story (docs/plans/README.md): the template filled with the
//! Story's words.
use super::story::Story;

/// The Story body quoted, cut at 2,000 characters.
fn words(body: &str) -> String {
    let body = body.trim();
    if body.is_empty() {
        return "> (the Story has no body: quote the owner's words here)".to_owned();
    }
    let cut: String = body.chars().take(2_000).collect();
    let mut lines: Vec<String> = cut
        .lines()
        .map(|l| format!("> {l}").trim_end().to_owned())
        .collect();
    if cut.len() < body.len() {
        lines.push("> [cut here]".to_owned());
    }
    lines.join("\n")
}

/// The template with the Story's title, link, goal, size, metric and words.
pub(crate) fn render(template: &str, story: &Story, date: &str) -> String {
    let issue = &story.issue;
    let goal = match &story.goal {
        Some((number, title)) => format!("[#{number}]({}) {title}", url_of(&issue.url, *number)),
        None => "none".to_owned(),
    };
    let field = |name: &str, empty: &str| {
        issue
            .fields
            .get(name)
            .cloned()
            .unwrap_or_else(|| empty.to_owned())
    };
    [
        ("{{story}}", format!("[#{}]({})", issue.number, issue.url)),
        ("{{goal}}", goal),
        ("{{size}}", field("Size", "not set")),
        ("{{metric}}", field("Metric", "none set")),
        ("{{date}}", date.to_owned()),
        ("{{words}}", words(&story.body)),
    ]
    .iter()
    .fold(template.to_owned(), |text, (key, value)| {
        text.replace(key, value)
    })
}

/// The URL of issue `number` beside the issue at `url`.
fn url_of(url: &str, number: u64) -> String {
    match url.rsplit_once('/') {
        Some((base, _)) => format!("{base}/{number}"),
        None => format!("#{number}"),
    }
}
