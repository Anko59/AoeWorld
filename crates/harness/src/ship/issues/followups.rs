//! File passing-review findings as Tasks in the planning tree, one per pull request and side.
//! For a pull request that names its issue (`SHIP_ISSUE=N`), minor findings and nits are one
//! comment on that issue instead: only critical and major ones open a Task.
use super::{
    Result, fingerprint,
    routing::{self, Config},
};
use crate::review::{
    Report,
    protocol::{Finding, Severity, Status},
};
use std::{collections::HashSet, path::Path};

/// [`file`] after a push, for the issue the pull request names; a failure is a warning.
pub(in crate::ship) fn after(
    root: &Path,
    url: &str,
    report: &Report,
    contributor: Option<&crate::ship::postpush::delivery::Contributor>,
) {
    if let Err(error) = file(root, url, report, contributor.and_then(|c| c.issue)) {
        eprintln!("warning: could not file follow-ups ({error}); file them by hand");
    }
}

pub(in crate::ship) fn file(
    root: &Path,
    url: &str,
    report: &Report,
    issue: Option<u64>,
) -> Result<()> {
    if url.chars().count() > 1_000 {
        return Err("pull request URL exceeds 1000 characters".into());
    }
    let pr = pr_number(url).ok_or_else(|| format!("no pull request number in {url}"))?;
    let config = Config::load(root)?;
    let minor = |f: &&Finding| matches!(f.reported.severity, Severity::Minor | Severity::Nit);
    let folded: Vec<String> = match issue {
        Some(_) => report
            .findings
            .iter()
            .filter(|f| matches!(f.status, Status::Confirmed | Status::Disputed))
            .filter(minor)
            .map(item)
            .collect(),
        None => Vec::new(),
    };
    if let (Some(number), false) = (issue, folded.is_empty()) {
        let body = clip(
            &format!(
                "**Minor review findings of PR #{pr}** ({}), not filed as issues:\n\n{}\n",
                inline(url),
                folded.join("\n")
            ),
            50_000,
        );
        let number = number.to_string();
        let args = ["issue", "comment", number.as_str(), "--body-file", "-"];
        super::Target::load(root)?.gh(root, &args, Some(body.as_bytes()))?;
    }
    for area in ["simulation", "harness"] {
        let mut findings: Vec<_> = report
            .findings
            .iter()
            .filter(|finding| matches!(finding.status, Status::Confirmed | Status::Disputed))
            .filter(|finding| Config::review_area(&finding.reported.file) == area)
            .filter(|finding| issue.is_none() || !minor(finding))
            .collect();
        findings.sort_by_key(|finding| match finding.reported.severity {
            Severity::Critical => 0,
            Severity::Major => 1,
            Severity::Minor => 2,
            Severity::Nit => 3,
        });
        let mut seen = HashSet::new();
        let lines: Vec<_> = findings
            .into_iter()
            .filter(|finding| {
                let title = clip(
                    &format!(
                        "Review finding at {}: {}",
                        location(finding),
                        inline(&finding.reported.claim)
                    ),
                    super::TITLE_LIMIT,
                );
                seen.insert(fingerprint(&title))
            })
            .map(item)
            .collect();
        if !lines.is_empty() {
            let heading = format!(
                "**PR #{pr} — {}**\n\nPassing review at {}:\n",
                inline(url),
                clip(&inline(&report.head), 600)
            );
            let mut body = heading;
            let total = lines.len();
            for (index, line) in lines.iter().enumerate() {
                let remaining = total - index - 1;
                let overflow = format!("\n… {remaining} more findings, see {}", inline(url));
                if body.chars().count() + line.chars().count() + overflow.chars().count() + 1
                    > 50_000
                {
                    body.push_str(&format!(
                        "\n… {} more findings, see {}",
                        total - index,
                        inline(url)
                    ));
                    break;
                }
                body.push_str(line);
                body.push('\n');
            }
            let side = if area == "simulation" {
                "game code"
            } else {
                "tooling"
            };
            let title = format!("Review findings of PR #{pr} ({side})");
            routing::task(root, &config, (area, "review-finding"), &title, &body);
        }
    }
    Ok(())
}

fn pr_number(url: &str) -> Option<u64> {
    let (rest, number) = url.trim_end_matches('/').rsplit_once('/')?;
    let number = number.parse().ok().filter(|n| *n > 0)?;
    rest.ends_with("/pull").then_some(number)
}

fn item(finding: &Finding) -> String {
    let location = location(finding);
    let severity = match finding.reported.severity {
        Severity::Critical => "critical",
        Severity::Major => "major",
        Severity::Minor => "minor",
        Severity::Nit => "nit",
    };
    let mut text = format!(
        "- [ ] {location} — {} ({severity}, {})",
        clip(&inline(&finding.reported.claim), 300),
        if finding.status == Status::Confirmed {
            "confirmed"
        } else {
            "disputed"
        }
    );
    for (label, value) in [
        ("Category", &finding.reported.category),
        ("Trigger", &finding.reported.trigger),
        ("Expected vs actual", &finding.reported.expected_vs_actual),
        ("Evidence", &finding.reported.evidence),
    ] {
        if !value.trim().is_empty() {
            text.push_str(&format!("\n  - {label}: {}", clip(&inline(value), 600)));
        }
    }
    text
}

fn location(finding: &Finding) -> String {
    let file = clip(&inline(&finding.reported.file), 160);
    match finding.reported.line {
        Some(line) => format!("{file}:{line}"),
        None => file,
    }
}

fn clip(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    format!("{}…", text.chars().take(limit - 1).collect::<String>())
}

fn inline(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '<' => "&lt;".to_owned(),
            '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}' => " ".to_owned(),
            c if c.is_control() => " ".to_owned(),
            c => c.to_string(),
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
#[path = "tests/followups.rs"]
mod tests;
