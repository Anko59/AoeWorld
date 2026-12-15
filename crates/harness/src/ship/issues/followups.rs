//! Collect unvoted suggestions in one PR comment. File serious follow-ups
//! as Tasks in the planning tree, one per pull request and side.
use super::{
    Result, fingerprint,
    routing::{self, Config},
};
use crate::review::{
    Report,
    protocol::{Finding, Severity, Status},
};
use std::{collections::HashSet, path::Path};

pub(in crate::ship) fn after(root: &Path, url: &str, report: &Report) {
    if let Err(error) = file(root, url, report) {
        eprintln!("warning: could not file follow-ups ({error})");
    }
}

fn file(root: &Path, url: &str, report: &Report) -> Result<()> {
    if url.chars().count() > 1_000 {
        return Err("pull request URL exceeds 1000 characters".into());
    }
    let pr = pr_number(url).ok_or_else(|| format!("no pull request number in {url}"))?;
    let history = if report.closing && report.increment.is_none() {
        crate::review::history(root, &report.branch)?
    } else {
        Vec::new()
    };
    // Closing reviews check fixes. Keep suggestions from this cycle only,
    // ending at the original approval even when publishing a reused copy.
    let source = report.reused_from.as_ref().unwrap_or(&report.head);
    let prior = history
        .iter()
        .rev()
        .filter(|r| r.finished <= report.started && r.complete())
        .filter(|r| !(r.head == *source && r.started == report.started))
        .take_while(|r| !r.passes());
    let mut seen = HashSet::new();
    let folded: Vec<String> = std::iter::once(report)
        .chain(prior)
        .flat_map(|r| &r.findings)
        .filter(|f| f.status == Status::Advisory)
        .map(item)
        .filter(|line| seen.insert(line.clone()))
        .collect();
    if !folded.is_empty() {
        let body = clip(
            &format!(
                "**Unverified suggestions for PR #{pr}** ({})\n\n{}\n",
                inline(url),
                folded.join("\n")
            ),
            50_000,
        );
        if let Err(error) = publish_advisories(root, pr, &body) {
            eprintln!("warning: could not publish review suggestions ({error})");
        }
    }
    if !report
        .findings
        .iter()
        .any(|f| matches!(f.status, Status::Confirmed | Status::Disputed))
    {
        return Ok(());
    }
    let config = Config::load(root)?;
    for area in ["simulation", "harness"] {
        let mut findings: Vec<_> = report
            .findings
            .iter()
            .filter(|finding| matches!(finding.status, Status::Confirmed | Status::Disputed))
            .filter(|finding| Config::review_area(&finding.reported.file) == area)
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

fn publish_advisories(root: &Path, pr: u64, body: &str) -> Result<()> {
    #[derive(serde::Deserialize)]
    struct Comment {
        body: String,
    }
    let target = super::Target::direct(root)?;
    let repo = target
        .repo
        .split_once('/')
        .map_or(target.repo.as_str(), |(_, repo)| repo);
    let endpoint = format!("repos/{repo}/issues/{pr}/comments?per_page=100");
    let pages = super::gh_call(
        root,
        &target.host,
        &["api", "--hostname", &target.host, "--paginate", &endpoint],
        None,
    )?;
    for page in serde_json::Deserializer::from_str(&pages).into_iter::<Vec<Comment>>() {
        if page?
            .iter()
            .any(|comment| comment.body.trim() == body.trim())
        {
            return Ok(());
        }
    }
    let number = pr.to_string();
    let args = ["pr", "comment", number.as_str(), "--body-file", "-"];
    target.gh(root, &args, Some(body.as_bytes()))?;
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
        match finding.status {
            Status::Advisory => "unverified",
            Status::Confirmed => "confirmed",
            Status::Disputed => "disputed",
            Status::Refuted => "refuted",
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
