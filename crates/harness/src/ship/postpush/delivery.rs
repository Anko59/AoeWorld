//! Who shipped a pull request and what its review cost, for the site (docs/shipping.md#delivery-data).
//! Two outputs: trailers on the squash commit that auto-merge makes, and one
//! hidden line on the review-marker comment that the site's collector reads.
//! The lane is `standard` for every change until the lane classifier exists.
use crate::{review::Report, ship::git};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

/// The line of the review-marker comment that holds the delivery data.
pub(crate) const TAG: &str = "<!-- aoe-delivery ";

/// The agent that ships: its session, runtime and model, the issues it names
/// and its lane. Values come from the environment, never from shell text.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Contributor {
    pub(crate) session: String,
    pub(crate) runtime: String,
    pub(crate) model: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) issues: Vec<u64>,
    /// `SHIP_ISSUE=none:<reason>`: why the change delivers no issue (For AI section).
    #[serde(skip)]
    pub(crate) no_issue: Option<String>,
    pub(crate) lane: String,
}

/// Runtimes as their own environment markers name them, the same markers
/// `make duel` reads; the session id is the runtime's own where it has one.
const RUNTIMES: [(&str, &str, Option<&str>); 4] = [
    ("CLAUDECODE", "claude", Some("CLAUDE_CODE_SESSION_ID")),
    ("CODEX_THREAD_ID", "codex", Some("CODEX_THREAD_ID")),
    ("CODEX_CI", "codex", None),
    ("PI_CODING_AGENT", "pi", None),
];

impl Contributor {
    /// `SHIP_SESSION`, `SHIP_AGENT` and `SHIP_MODEL` win over what the runtime
    /// says of itself; no runtime names its model, so `SHIP_MODEL` is the only
    /// source of it. `SHIP_ISSUE` lists positive issue numbers.
    pub(crate) fn from_env(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let mut found: Vec<_> = RUNTIMES
            .iter()
            .filter(|(marker, ..)| get(marker).is_some())
            .collect();
        found.dedup_by_key(|(_, runtime, _)| *runtime);
        let detected = (found.len() == 1).then(|| found[0]);
        let runtime = get("SHIP_AGENT")
            .or_else(|| detected.map(|(_, runtime, _)| (*runtime).to_owned()))
            .unwrap_or_else(|| "unknown".into());
        let session = get("SHIP_SESSION")
            .or_else(|| detected.and_then(|entry| entry.2).and_then(&get))
            .unwrap_or_else(|| "unknown".into());
        let none = get("SHIP_ISSUE")
            .as_deref()
            .and_then(|t| t.strip_prefix("none:"))
            .map(clean_reason);
        if none.as_ref().is_some_and(String::is_empty) {
            return Err("SHIP_ISSUE=none:<reason>: say why no issue is delivered".into());
        }
        let issues = get("SHIP_ISSUE")
            .filter(|_| none.is_none())
            .map(|text| crate::planning::ship_issue::numbers(&text))
            .transpose()?
            .unwrap_or_default();
        let contributor = Self {
            session: clean(&session),
            runtime: clean(&runtime),
            model: clean(
                &get("SHIP_MODEL")
                    .or_else(|| {
                        let projects = get("AOE_CLAUDE_PROJECTS")?;
                        (runtime == "claude").then_some(())?;
                        model_from_transcript(Path::new(&projects), &session)
                    })
                    .unwrap_or_else(|| "unknown".into()),
            ),
            issues,
            no_issue: none,
            lane: "standard".into(),
        };
        if squash_body(&[], &contributor).chars().count() + SUBJECT_ROOM + 2 > MESSAGE_LIMIT {
            return Err("SHIP_ISSUE list will not fit in the merge commit".into());
        }
        Ok(contributor)
    }

    /// The commit trailers, in a fixed order.
    pub(crate) fn trailers(&self) -> Vec<(&'static str, String)> {
        let mut out = vec![
            ("Agent-Session", self.session.clone()),
            ("Agent-Runtime", self.runtime.clone()),
            ("Agent-Model", self.model.clone()),
            ("Lane", self.lane.clone()),
        ];
        if !self.issues.is_empty() {
            let names = self
                .issues
                .iter()
                .map(|n| format!("#{n}"))
                .collect::<Vec<_>>();
            out.push(("Issue", names.join(", ")));
        }
        out
    }
}

/// The model of a Claude Code session, from its own transcript: the newest
/// `<projects>/<folder>/<session>.jsonl` (`colima.sh` names the folder of the
/// Mac's transcripts in `AOE_CLAUDE_PROJECTS`), whose last entry naming a model
/// says which one answered last. Only the last 1 MiB is read.
pub(crate) fn model_from_transcript(projects: &Path, session: &str) -> Option<String> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    if session.is_empty() || !session.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return None;
    }
    let newest = std::fs::read_dir(projects)
        .ok()?
        .flatten()
        .map(|folder| folder.path().join(format!("{session}.jsonl")))
        .filter_map(|file| Some((std::fs::metadata(&file).ok()?.modified().ok()?, file)))
        .max()?
        .1;
    let mut handle = std::fs::File::open(newest).ok()?;
    let length = handle.metadata().ok()?.len();
    handle
        .seek(SeekFrom::Start(length.saturating_sub(1 << 20)))
        .ok()?;
    let mut tail = Vec::new();
    handle.read_to_end(&mut tail).ok()?;
    let text = String::from_utf8_lossy(&tail);
    let at = text.rfind("\"model\":\"")? + "\"model\":\"".len();
    let model: String = text[at..].chars().take_while(|c| *c != '"').collect();
    let plain = !model.is_empty()
        && model.len() <= 100
        && model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._[]".contains(c));
    plain.then_some(model)
}

/// A reason on one line, at most 300 printable characters.
fn clean_reason(value: &str) -> String {
    let line: String = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(300)
        .collect();
    line.trim().to_owned()
}

/// A trailer value: one line of at most 100 printable characters.
fn clean(value: &str) -> String {
    let line: String = value
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect();
    match line.trim() {
        "" => "unknown".into(),
        text => text.to_owned(),
    }
}

/// GitHub refuses a squash commit message longer than this many characters
/// ("Commit message is too long"), and auto-merge is then never armed.
pub(crate) const MESSAGE_LIMIT: usize = 16_383;

/// Room kept for the subject (the pull request title) and the blank line.
const SUBJECT_ROOM: usize = 512;

/// The squash commit body GitHub would write from the branch's commit
/// messages (one commit: its body; several: each message as a `* ` item),
/// with the trailers joined to its last trailer block. A body that would pass
/// [`MESSAGE_LIMIT`] lists the commit subjects only, and is cut if even those
/// do not fit; the trailers are always kept whole.
pub(crate) fn squash_body(messages: &[String], contributor: &Contributor) -> String {
    let trailers = contributor
        .trailers()
        .iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    let budget = MESSAGE_LIMIT.saturating_sub(SUBJECT_ROOM + trailers.chars().count() + 2);
    let body = fitted(messages, budget);
    let last = body.rsplit("\n\n").next().unwrap_or_default();
    if body.is_empty() {
        trailers
    } else if is_trailer_block(last) {
        format!("{body}\n{trailers}")
    } else {
        format!("{body}\n\n{trailers}")
    }
}

/// The listed body when it fits `budget` characters; else the subjects with a
/// note; else those cut to the budget.
fn fitted(messages: &[String], budget: usize) -> String {
    let full = match messages {
        [one] => one
            .trim()
            .split_once('\n')
            .map_or(String::new(), |(_, rest)| rest.trim().to_owned()),
        many => many
            .iter()
            .map(|m| format!("* {}", m.trim()))
            .collect::<Vec<_>>()
            .join("\n\n"),
    };
    if full.chars().count() <= budget {
        return full;
    }
    let note = "Commit bodies omitted: the full messages pass GitHub's limit; \
                the branch history keeps them.";
    let subjects = messages
        .iter()
        .map(|m| format!("* {}", m.trim().lines().next().unwrap_or_default()))
        .collect::<Vec<_>>()
        .join("\n");
    let listed = format!("{subjects}\n\n{note}");
    if listed.chars().count() <= budget {
        return listed;
    }
    let cut = "\n[cut to fit GitHub's limit]";
    let kept: String = subjects
        .chars()
        .take(budget.saturating_sub(cut.chars().count()))
        .collect();
    format!("{kept}{cut}")
}

/// Every line of `paragraph` is a `Key: value` trailer.
fn is_trailer_block(paragraph: &str) -> bool {
    !paragraph.trim().is_empty()
        && paragraph.lines().all(|line| {
            line.split_once(": ").is_some_and(|(key, _)| {
                !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            })
        })
}

/// The squash commit body of the reviewed head: its own commits since the
/// review's merge base, oldest first. Commits whose message dev already holds
/// are left out: a merged stacked parent's commits come back with the
/// catch-up merge under their old hashes, while dev has them as its squash.
pub(crate) fn commit_body(root: &Path, report: &Report, contributor: &Contributor) -> String {
    let range = format!("{}..{}", report.merge_base, report.head);
    let messages = log(root, &["--reverse", &range]);
    let since = git::git(root, &["log", "--reverse", "--format=%ct", &range])
        .ok()
        .and_then(|times| times.lines().next().map(str::to_owned));
    let landed = since.map_or_else(Vec::new, |time| {
        let since = format!("--since=@{time}");
        log(root, &[&since, "--max-count=500", &report.merge_base])
    });
    crate::planning::ship_issue::references(&squash_body(&own(messages, &landed), contributor))
}

/// GitHub titles the squash of a single commit with that commit's own subject, not with the pull
/// request's title. One that would close an issue is rewritten like the rest of the message.
pub(crate) fn commit_subject(root: &Path, report: &Report, url: &str) -> Option<String> {
    let range = format!("{}..{}", report.merge_base, report.head);
    let [only] = log(root, &[&range]).try_into().ok()?;
    harmless_subject(&only, url)
}

pub(crate) fn harmless_subject(message: &str, url: &str) -> Option<String> {
    let subject = message.trim().lines().next()?;
    let harmless = crate::planning::ship_issue::references(subject);
    let number = url.rsplit('/').next()?;
    (harmless != subject).then(|| format!("{harmless} (#{number})"))
}

/// The full messages `git log` lists with `args`.
fn log(root: &Path, args: &[&str]) -> Vec<String> {
    let mut call = vec!["log", "--format=%B%x00"];
    call.extend_from_slice(args);
    git::git(root, &call)
        .map(|log| {
            log.split('\0')
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Shorter texts are too common to say a commit has landed.
const LANDED_MIN: usize = 64;

/// `messages` without those whose text, or whose body after the subject, a
/// `landed` message already contains (a squash lists each commit as `* `
/// item, or keeps a single commit's body), as written or with its issue links made harmless.
pub(crate) fn own(messages: Vec<String>, landed: &[String]) -> Vec<String> {
    let held = |text: &str| {
        let published = crate::planning::ship_issue::references(text);
        text.chars().count() >= LANDED_MIN
            && landed
                .iter()
                .any(|l| l.contains(text) || l.contains(&published))
    };
    messages
        .into_iter()
        .filter(|m| {
            let body = m.split_once('\n').map_or("", |(_, rest)| rest.trim());
            !held(m.trim()) && !held(body)
        })
        .collect()
}

/// Keep the panel even on clean reviews. A clustered defect counts once,
/// with all its reporters. Never copy claims, paths, votes or prompts here.
fn review_yield(report: &Report) -> Value {
    let source = |index: usize, round: u32| {
        let persona = if index == crate::review::closing::CARRIED {
            "carried"
        } else {
            report.personas.get(index).map_or("unknown", String::as_str)
        };
        json!({"persona": persona, "round": round})
    };
    let findings: Vec<_> = report
        .findings
        .iter()
        .map(|finding| {
            let reporters: Vec<_> = std::iter::once(source(finding.reporter, finding.round))
                .chain(finding.members.iter().map(|m| source(m.reporter, m.round)))
                .collect();
            json!({
                "reporters": reporters,
                "severity": finding.reported.severity,
                "status": finding.status,
                "blocking": crate::review::protocol::blocking(finding),
                "test_integrity": finding.test_integrity(),
            })
        })
        .collect();
    json!({
        "started": report.started,
        "tier": report.tier,
        "closing": report.closing,
        "complete": report.complete(),
        "passed": report.passes(),
        "personas": report.personas,
        "findings": findings,
    })
}

/// What the reviews of a branch cost, read from its stored reports.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Delivery {
    pub(crate) version: u8,
    pub(crate) head: String,
    pub(crate) tier: String,
    pub(crate) grade: u8,
    pub(crate) closing: bool,
    /// Reviews that ran (reuse reports excluded).
    pub(crate) reviews: u32,
    /// Rounds of every review that ran, added up.
    pub(crate) rounds: u32,
    /// Wall time of every review that ran, added up.
    pub(crate) review_seconds: u64,
    /// Reviewed heads after the first: each is a `make ship` after a fix.
    pub(crate) reships: u32,
    /// When the first review of the branch started (Unix seconds).
    pub(crate) first_review: u64,
    /// Null if the history would crowd out the review marker.
    pub(crate) review_yield: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) contributor: Option<Contributor>,
}

impl Delivery {
    /// The delivery of `report`, the review being published, given every
    /// stored review of its branch.
    pub(crate) fn of(
        report: &Report,
        history: &[Report],
        contributor: Option<&Contributor>,
    ) -> Self {
        let mut ran: Vec<&Report> = history
            .iter()
            .filter(|r| r.reused_from.is_none())
            .filter(|r| {
                report.reused_from.is_some() || r.head != report.head || r.started != report.started
            })
            .collect();
        if report.reused_from.is_none() {
            ran.push(report);
        }
        let mut heads: Vec<&str> = ran.iter().map(|r| r.head.as_str()).collect();
        heads.sort_unstable();
        heads.dedup();
        Self {
            version: 1,
            head: report.head.clone(),
            tier: report.tier.clone(),
            grade: report.grade,
            closing: report.closing,
            review_yield: Some(ran.iter().map(|r| review_yield(r)).collect()),
            reviews: ran.len() as u32,
            rounds: ran.iter().map(|r| r.rounds).sum(),
            review_seconds: ran
                .iter()
                .map(|r| r.finished.saturating_sub(r.started))
                .sum(),
            reships: (heads.len() as u32).saturating_sub(1),
            first_review: ran
                .iter()
                .map(|r| r.started)
                .min()
                .unwrap_or(report.started),
            contributor: contributor.cloned(),
        }
    }

    /// Reserve room for the review marker in GitHub's 65,536-character
    /// comment. Count after escaping so no value can close the comment early.
    pub(crate) fn render(mut self) -> String {
        let encode = |data: &Self| {
            serde_json::to_string(data)
                .unwrap_or_default()
                .replace('>', "\\u003e")
        };
        let mut json = encode(&self);
        if json.len() > 60_000 {
            self.review_yield = None;
            json = encode(&self);
        }
        format!("{TAG}{json} -->")
    }

    /// The delivery line of a comment body, if it has one.
    #[cfg(test)]
    pub(crate) fn parse(body: &str) -> Option<Self> {
        body.lines()
            .find_map(|line| line.strip_prefix(TAG)?.strip_suffix(" -->"))
            .and_then(|json| serde_json::from_str(json).ok())
    }
}

/// Explicit links only. Check each issue again after review, including when
/// several Tasks belong to one Story (docs/planning.md#ship).
pub(crate) fn closing_lines(
    contributor: Option<&Contributor>,
    closes: impl Fn(u64) -> bool,
) -> Vec<String> {
    contributor
        .into_iter()
        .flat_map(|c| &c.issues)
        .map(|&n| {
            let keyword = if closes(n) { "Closes" } else { "Refs" };
            format!("{keyword} #{n}")
        })
        .collect()
}

/// Adds the links to the description. A `Refs #N` line of the author keeps #N open.
pub(crate) fn close_issue(
    path: &Path,
    contributor: Option<&Contributor>,
    closes: impl Fn(u64) -> bool,
) -> std::io::Result<()> {
    let text = std::fs::read_to_string(path)?;
    let finished = |n| !crate::planning::ship_issue::kept_open(&text, n) && closes(n);
    let extra = closing_lines(contributor, finished)
        .into_iter()
        .filter(|link| !text.lines().any(|l| l.trim() == link))
        .collect::<Vec<_>>();
    if !extra.is_empty() {
        std::fs::write(
            path,
            format!("{}\n\n{}\n", text.trim_end(), extra.join("\n")),
        )?;
    }
    Ok(())
}
