//! `make issue` records out-of-scope work; `make next` selects the next task.
//! `make ship` files a passing review's leftovers ([`followups`]) and the
//! nightly workflow triages its failing jobs ([`triage`]) in configured workstreams.
use super::git;
use serde::Deserialize;
use std::{
    collections::HashSet,
    io::{Read, Write},
    path::Path,
    process::Stdio,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(super) const AGENT_LABEL: &str = "agent-found";
const MARKER: &str = "<!-- aoe-fingerprint: ";
const TITLE_LIMIT: usize = 256;
const BODY_LIMIT: usize = 60_000;
const ISSUE_CAP: usize = 10_000;

pub(super) mod dev_ci;
mod flaky;
pub(super) mod followups;
mod routing;
use crate::planning::link::Placement;
use routing::{Config, existing, in_tree};
pub(super) mod triage;

#[derive(Clone, Debug)]
struct Issue {
    number: u64,
    title: String,
    fingerprint_marker: Option<String>,
    /// The key of a `<!-- flaky: KEY -->` marker (the flaky-test report's own dedupe).
    flaky: Option<String>,
    labels: Vec<Label>,
    url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IssueResponse {
    number: u64,
    title: String,
    body: Option<String>,
    #[serde(default)]
    labels: Vec<Label>,
    #[serde(default, rename = "html_url")]
    url: String,
    #[serde(default, rename = "pull_request")]
    pull_request: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Deserialize)]
struct Label {
    name: String,
}

impl Issue {
    fn has_label(&self, wanted: &str) -> bool {
        self.labels.iter().any(|label| label.name == wanted)
    }
}

fn fingerprint(title: &str) -> String {
    let normalized = title
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    blake3::hash(normalized.as_bytes()).to_hex()[..16].to_owned()
}

fn fingerprint_marker(body: &str) -> Option<String> {
    let marker = body.rsplit_once(MARKER)?.1.split_once(" -->")?.0;
    (marker.len() == 16 && marker.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| marker.to_owned())
}

const FLAKY_MARKER: &str = "<!-- flaky: ";

fn flaky_marker(body: &str) -> Option<String> {
    Some(
        body.rsplit_once(FLAKY_MARKER)?
            .1
            .split_once(" -->")?
            .0
            .to_owned(),
    )
}

fn contains_marker_prefix(value: &str) -> bool {
    let normalized = value
        .chars()
        .filter(|character| !character.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect::<String>();
    normalized.contains("<!--aoe-fingerprint:")
}

fn validate_text(field: &str, value: &str, limit: usize) -> Result<()> {
    if value.chars().count() > limit {
        return Err(format!("{field} exceeds {limit} characters").into());
    }
    if value
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Err(format!("{field} contains a forbidden control character").into());
    }
    Ok(())
}

fn allowed_label(label: &str) -> bool {
    // Priority and area are the planning tree's fields (`priority:`, `area:` header lines).
    label == "blocked"
}

fn labels_from(value: &str) -> Result<Vec<String>> {
    let mut labels = vec![AGENT_LABEL.to_owned()];
    let mut seen = HashSet::from([AGENT_LABEL.to_owned()]);
    for label in value.split(',').map(str::trim) {
        if label.is_empty() {
            continue;
        }
        if !allowed_label(label) {
            return Err(format!("label `{label}` is not allowed").into());
        }
        if seen.insert(label.to_owned()) {
            labels.push(label.to_owned());
        }
    }
    Ok(labels)
}

fn marker_line(title: &str) -> String {
    format!("\n\n{MARKER}{} -->\n", fingerprint(title))
}

fn marked_body(body: &str, title: &str) -> Result<String> {
    validate_text("ISSUE_BODY", body, BODY_LIMIT)?;
    let marked = format!("{}{}", body.trim_end(), marker_line(title));
    validate_text("ISSUE_BODY", &marked, BODY_LIMIT)?;
    Ok(marked)
}

fn gh_call(root: &Path, _host: &str, args: &[&str], input: Option<&[u8]>) -> Result<String> {
    let mut command = super::github::account::gh()?;
    command
        .current_dir(root)
        .args(args)
        .env_remove("GH_HOST")
        .env_remove("GH_REPO");
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(input) = input {
        child
            .stdin
            .take()
            .ok_or("gh stdin was not piped")?
            .write_all(input)?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(format!(
            "gh {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn open_issues(root: &Path, host: &str, repository: &str) -> Result<Vec<Issue>> {
    let endpoint = format!("repos/{repository}/issues?state=open&per_page=100");
    let mut child = super::github::account::gh()?
        .current_dir(root)
        .args(["api", "--hostname", host, "--paginate", &endpoint])
        .env_remove("GH_HOST")
        .env_remove("GH_REPO")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let stdout = child.stdout.take().ok_or("gh stdout was not piped")?;
    let parsed = parse_issue_pages(stdout);
    if parsed.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let issues = parsed?;
    if !status.success() {
        return Err(
            format!("gh api --hostname {host} --paginate {endpoint} failed with {status}").into(),
        );
    }
    Ok(issues)
}

fn parse_issue_pages<R: Read>(reader: R) -> Result<Vec<Issue>> {
    let mut issues = Vec::new();
    for page in serde_json::Deserializer::from_reader(reader).into_iter::<Vec<IssueResponse>>() {
        for response in page? {
            let fingerprint_marker = response.body.as_deref().and_then(fingerprint_marker);
            let flaky = response.body.as_deref().and_then(flaky_marker);
            if response.pull_request.is_some() {
                continue;
            }
            if issues.len() == ISSUE_CAP {
                return Err(format!(
                    "origin has more than {ISSUE_CAP} open issues; refusing incomplete issue selection"
                )
                .into());
            }
            issues.push(Issue {
                number: response.number,
                title: response.title,
                fingerprint_marker,
                flaky,
                labels: response.labels,
                url: response.url,
            });
        }
    }
    Ok(issues)
}

fn duplicate_index(issues: &[Issue], title: &str) -> Option<usize> {
    let digest = fingerprint(title);
    issues.iter().position(|issue| {
        fingerprint(&issue.title) == digest
            && issue.fingerprint_marker.as_deref() == Some(digest.as_str())
            && issue.has_label(AGENT_LABEL)
    })
}

fn repository(root: &Path) -> Result<(String, String)> {
    let (host, path) = git::origin_host_repository(root)?;
    Ok((host.clone(), format!("{host}/{path}")))
}

/// The origin repository and its open issues, listed once per command.
struct Target {
    host: String,
    repo: String,
    issues: Vec<Issue>,
}

impl Target {
    fn direct(root: &Path) -> Result<Self> {
        let (host, repo) = repository(root)?;
        Ok(Self {
            host,
            repo,
            issues: Vec::new(),
        })
    }

    fn load(root: &Path) -> Result<Self> {
        let (host, repo) = repository(root)?;
        let issues = open_issues(
            root,
            &host,
            repo.split_once('/').map(|(_, r)| r).unwrap_or(&repo),
        )?;
        Ok(Self { host, repo, issues })
    }

    fn gh(&self, root: &Path, args: &[&str], input: Option<&[u8]>) -> Result<String> {
        let mut full = args.to_vec();
        full.extend(["--repo", &self.repo]);
        gh_call(root, &self.host, &full, input)
    }

    /// Comment `note` on the agent-found duplicate of `title` (or, with a
    /// `key`, on the open issue whose `<!-- flaky: key -->` marker matches),
    /// or open a new issue with `labels` and `body` (marked here, sent on
    /// standard input).
    fn file(
        &self,
        root: &Path,
        title: &str,
        labels: &[String],
        body: &str,
        note: &str,
        key: Option<&str>,
    ) -> Result<String> {
        marked_body(body, title)?;
        if let Some(index) = existing(&self.issues, title, key) {
            let number = self.issues[index].number.to_string();
            self.gh(
                root,
                &["issue", "comment", &number, "--body-file", "-"],
                Some(note.as_bytes()),
            )?;
            return Ok(format!(
                "already open, commented on {}",
                self.issues[index].url
            ));
        }
        self.create(root, title, labels, body)
    }

    /// The one path every issue writer files through: the placement is checked
    /// before anything opens, the issue is filed (or its duplicate commented
    /// on), then it gets its type, fields, status and parent. Returns what was
    /// done and, when it was placed, a line saying so.
    fn file_in_tree(
        &self,
        root: &Path,
        (title, labels, body, note): (&str, &[String], &str, &str),
        placement: &crate::planning::link::Placement,
        key: Option<&str>,
    ) -> Result<(String, Option<String>)> {
        let placed = || -> Result<_> {
            let (owner, name) = crate::planning::repository(root)?;
            let graphql = move |query: &str, variables: &serde_json::Value| {
                crate::planning::graphql(root, query, variables)
            };
            Ok((owner, name, graphql))
        };
        if !placement.is_empty() {
            let (owner, name, graphql) = placed()?;
            crate::planning::link::precheck(&graphql, (&owner, &name), placement)?;
        }
        let outcome = self.file(root, title, labels, body, note, key)?;
        // Placed when opened, and again when the same document finds its open
        // duplicate: a placement that failed after the issue opened is redone
        // by filing again.
        // A keyed (automated) filing only places what it opened: a later night comments and
        // leaves the parent and fields a person set alone.
        let url = outcome.strip_prefix("opened ").or_else(|| {
            key.is_none()
                .then(|| outcome.strip_prefix("already open, commented on "))
                .flatten()
        });
        let mut line = None;
        if let Some(number) = url
            .and_then(crate::planning::link::number_of)
            .filter(|_| !placement.is_empty())
        {
            let (owner, name, graphql) = placed()?;
            crate::planning::link::place(&graphql, (&owner, &name), number, placement)?;
            line = Some(format!(
                "#{number} placed{}{}",
                placement
                    .kind
                    .as_deref()
                    .map(|k| format!(", type {k}"))
                    .unwrap_or_default(),
                placement
                    .parent
                    .map(|p| format!(", under #{p}"))
                    .unwrap_or_default()
            ));
        }
        Ok((outcome, line))
    }

    /// Open an issue whose body is marked with the title's fingerprint.
    fn create(&self, root: &Path, title: &str, labels: &[String], body: &str) -> Result<String> {
        validate_text("ISSUE_TITLE", title, TITLE_LIMIT)?;
        let body = marked_body(body, title)?;
        for label in labels {
            self.gh(
                root,
                &["label", "create", label, "--force", "--color", "BFD4F2"],
                None,
            )?;
        }
        let mut args = vec!["issue", "create", "--title", title, "--body-file", "-"];
        for label in labels {
            args.extend(["--label", label]);
        }
        Ok(format!(
            "opened {}",
            self.gh(root, &args, Some(body.as_bytes()))?
        ))
    }
}

pub(super) fn issue(root: &Path) -> Result<()> {
    issue_numbered(root, std::io::stdin().lock()).map(|_| ())
}

#[cfg(test)]
pub(super) fn issue_with_input<R: Read>(root: &Path, input: R) -> Result<()> {
    issue_numbered(root, input).map(|_| ())
}

pub(super) fn issue_numbered<R: Read>(root: &Path, input: R) -> Result<Option<u64>> {
    if !crate::agents::issue_commands_allowed() {
        return Err(
            "make issue is available only to the main session, testers and implementers".into(),
        );
    }
    let mut bytes = Vec::new();
    input
        .take(((BODY_LIMIT + TITLE_LIMIT + 1_024) * 4 + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > (BODY_LIMIT + TITLE_LIMIT + 1_024) * 4 {
        return Err("issue input exceeds the maximum UTF-8 byte size".into());
    }
    let input = String::from_utf8(bytes).map_err(|_| "issue input is not valid UTF-8")?;
    // `type:` and `parent:` place the issue in the planning tree (docs/planning.md#filing).
    let (input, placement) = crate::planning::link::split(&input)?;
    let (title, labels, body) = parse_issue_input(&input)?;
    validate_text("ISSUE_TITLE", &title, TITLE_LIMIT)?;
    if contains_marker_prefix(&title) || contains_marker_prefix(&body) {
        return Err("issue title and body must not contain the reserved fingerprint marker".into());
    }
    // Refuse an oversized body before any GitHub call.
    marked_body(&body, &title)?;
    let placement = in_tree(&Config::load(root)?, placement)?;
    let (outcome, placed) = Target::load(root)?.file_in_tree(
        root,
        (
            &title,
            &labels,
            &body,
            "Duplicate request filed; keeping this issue as the shared task.",
        ),
        &placement,
        None,
    )?;
    println!("issue: {outcome}");
    if let Some(placed) = placed {
        println!("issue: {placed}");
    }
    let url = outcome.strip_prefix("opened ");
    Ok(url
        .or_else(|| outcome.strip_prefix("already open, commented on "))
        .and_then(crate::planning::link::number_of))
}

pub(super) fn next(root: &Path) -> Result<()> {
    if !crate::agents::issue_commands_allowed() {
        return Err(
            "make next is available only to the main session, testers and implementers".into(),
        );
    }
    let (_, repository) = git::origin_host_repository(root)?;
    super::postpush::reship::print(root, &repository)?;
    // The planning tree (docs/planning.md#next): one cached query.
    // Fresh: a cached tree could name an issue just closed, taken or blocked.
    let issues = crate::planning::tree::load(root, true)?;
    match crate::planning::next::rank(&issues).first() {
        Some(issue) => println!(
            "{}\nduel: {}",
            crate::planning::next::describe(issue, &issues),
            crate::planning::next::hint(issue)
        ),
        None => println!("no open issue is ready"),
    }
    // A planned Story whose Tasks are all done gets its success measure restated.
    if crate::agents::main_session() {
        match crate::planning::plan::conform::command(root, &issues) {
            Ok(done) => done.iter().for_each(|n| {
                println!("success check: the measure of #{n}'s plan is restated on it")
            }),
            Err(error) => eprintln!("success check skipped: {error}"),
        }
    }
    Ok(())
}

fn parse_issue_input(input: &str) -> Result<(String, Vec<String>, String)> {
    let (header, body) = input
        .split_once("\n\n")
        .ok_or("issue input must have a blank line between its header and body")?;
    let mut lines = header.lines();
    let title = lines.next().ok_or("issue title is required")?.to_owned();
    if title.is_empty() {
        return Err("issue title is required".into());
    }
    let labels = match lines.next() {
        Some(line) if line.starts_with("labels: ") => labels_from(&line[8..])?,
        Some(_) => return Err("the second header line must be `labels: a, b`".into()),
        None => labels_from("")?,
    };
    if lines.next().is_some() {
        return Err("issue input has too many header lines".into());
    }
    Ok((title, labels, body.to_owned()))
}

#[cfg(test)]
#[path = "issues/tests/stub.rs"]
mod test_stub;
#[cfg(test)]
#[path = "issues/tests/mod.rs"]
pub(in crate::ship) mod tests;
