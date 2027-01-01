//! Who shipped a pull request and what its review cost, for the site (docs/post-push.md#delivery-data).
//! Two outputs: trailers on the squash commit that auto-merge makes, and one
//! hidden line on the review-marker comment that the site's collector reads.
use crate::{review::Report, ship::git};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use std::{collections::BTreeSet, fs, io::Write, time::SystemTime};

/// The line of the review-marker comment that holds the delivery data.
const TAG: &str = "<!-- aoe-delivery ";

/// The agent that ships: its session, runtime and model, and the issues it names. Values come from the environment, never from shell text.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
struct Contributor {
    session: String,
    runtime: String,
    model: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    issues: Vec<u64>,
}

/// Runtime and session identifiers from the launching process.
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
    fn from_env(body: &str) -> Self {
        let get = super::env;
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
            .or_else(|| detected.and_then(|entry| entry.2).and_then(get))
            .unwrap_or_else(|| "unknown".into());
        let issues = body
            .lines()
            .filter_map(|line| super::directive(line, "Closes"))
            .collect();
        Self {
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
        }
    }

    /// The commit trailers, in a fixed order.
    fn trailers(&self) -> Vec<(&'static str, String)> {
        let mut out = vec![
            ("Agent-Session", self.session.clone()),
            ("Agent-Runtime", self.runtime.clone()),
            ("Agent-Model", self.model.clone()),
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
fn model_from_transcript(projects: &Path, session: &str) -> Option<String> {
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

fn clean(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-._[]".contains(*c))
        .take(100)
        .collect()
}

#[derive(Serialize, Deserialize)]
struct Attempt {
    head: String,
    seconds: u64,
    outcome: Value,
    suggestions: Vec<String>,
}

pub(super) struct Delivery {
    pub grade: u8,
    pub trailers: String,
    marker: String,
    suggestions: BTreeSet<String>,
}

// History feeds the delivery page only. A past grade never authorizes a push.
pub(super) fn record(
    root: &Path,
    subject: &git::Subject,
    report: &Report,
    start: SystemTime,
    body: &str,
) -> super::Result<Delivery> {
    let seconds = start.elapsed()?.as_secs();
    let started = start.duration_since(SystemTime::UNIX_EPOCH)?.as_secs();
    let findings = report
        .findings
        .iter()
        .map(|f| {
            json!({
                "reporters":[{"persona":"independent","round":1}],"severity":f.severity,
                "status":if f.severity=="minor" {"advisory"} else {"confirmed"},
                "blocking":f.severity!="minor","test_integrity":f.test_integrity
            })
        })
        .collect::<Vec<_>>();
    let attempt = Attempt {
        head: subject.head.clone(),
        seconds,
        outcome: json!({"started":started,"tier":"high","closing":false,"complete":true,
            "passed":report.passed(),"personas":["independent"],"findings":findings}),
        suggestions: report
            .findings
            .iter()
            .filter(|f| f.severity == "minor")
            .map(|f| f.detail.clone())
            .collect(),
    };
    let dir = crate::hooks::common_directory(root)?.join("aoe-ship/delivery");
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.jsonl", blake3::hash(subject.branch.as_bytes())));
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    file.lock()?;
    let mut history: Vec<Attempt> = fs::read_to_string(&path)?
        .lines()
        .filter(|s| !s.is_empty())
        .filter_map(|line| match serde_json::from_str(line) {
            Ok(entry) => Some(entry),
            Err(error) => {
                eprintln!("ship: ignoring incomplete review history entry: {error}");
                None
            }
        })
        .collect();
    if !report.reused || history.is_empty() {
        writeln!(file, "\n{}", serde_json::to_string(&attempt)?)?;
        history.push(attempt);
    }
    drop(file);
    let first = history.first().ok_or("missing review history")?;
    let heads = history.iter().map(|a| &a.head).collect::<BTreeSet<_>>();
    let outcomes = history.iter().map(|a| &a.outcome).collect::<Vec<_>>();
    let contributor = Contributor::from_env(body);
    let trailers = contributor
        .trailers()
        .into_iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut data = json!({"version":1,"head":subject.head,"tier":"high","grade":report.grade,
        "closing":false,"reviews":history.len(),"rounds":history.len(),
        "review_seconds":history.iter().map(|a|a.seconds).sum::<u64>(),
        "first_review":first.outcome["started"],"reships":heads.len()-1,
        "review_yield":outcomes,"contributor":contributor});
    if data.to_string().len() > 60_000 {
        data["review_yield"] = Value::Null;
    }
    let marker = format!(
        "<!-- aoe-harness:review-marker -->\n{TAG}{} -->",
        data.to_string().replace('>', "\\u003e")
    );
    let suggestions = history.into_iter().flat_map(|a| a.suggestions).collect();
    Ok(Delivery {
        grade: report.grade,
        trailers,
        marker,
        suggestions,
    })
}

impl Delivery {
    pub(super) fn comment(&self, root: &Path, repo: &str, pr: u64) -> super::Result<()> {
        let endpoint = format!("repos/{repo}/issues/{pr}/comments");
        let mut body = format!("{}\nIndependent review **{}/10**", self.marker, self.grade);
        if !self.suggestions.is_empty() {
            body.push_str(&format!("\n\n**Unverified suggestions for PR #{pr}**\n"));
            for note in &self.suggestions {
                body.push_str(&format!("\n- [ ] {note}"));
            }
        }
        let pages = super::gh(root, &["api", &endpoint, "--paginate", "--slurp"])?;
        let comments: Vec<Vec<Value>> = serde_json::from_str(&pages)?;
        let previous = comments.iter().flatten().rev().find(|c| {
            matches!(
                c["author_association"].as_str(),
                Some("OWNER" | "MEMBER" | "COLLABORATOR")
            ) && c["body"]
                .as_str()
                .is_some_and(|s| s.starts_with("<!-- aoe-harness:review-marker -->"))
        });
        let (method, url) = match previous.and_then(|c| c["id"].as_u64()) {
            Some(id) => ("PATCH", format!("repos/{repo}/issues/comments/{id}")),
            None => ("POST", endpoint),
        };
        super::gh(
            root,
            &[
                "api",
                "--silent",
                "--method",
                method,
                &url,
                "-f",
                &format!("body={}", body.chars().take(65_536).collect::<String>()),
            ],
        )?;
        Ok(())
    }
}
