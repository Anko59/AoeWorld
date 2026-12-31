//! Puts `results.json` on the `ai-results` branch through the GitHub API. The
//! branch always holds exactly one commit without a parent, replaced each
//! time: results never pile up in any history, and `dev` never sees them.
use super::Result;
use serde_json::{Value, json};
use std::{io::Write as _, process::Stdio};

pub(crate) const BRANCH: &str = "ai-results";
const REPOSITORY: &str = "Anko59/AoeWorld";
const README: &str = "Results of the AI tournament, read by https://anko59.github.io/AoeWorld/ai.html.\n\
Written by `make ai-dashboard`; one commit, replaced on every update (docs/site.md on dev).\n";

fn api(method: &str, path: &str, body: &Value) -> std::result::Result<Value, String> {
    let mut command = crate::ship::gh_command()?;
    let mut child = command
        .args(["api", "--method", method, "--input", "-"])
        .arg(format!("repos/{REPOSITORY}/{path}"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("gh: {e}"))?;
    // Dropped at the end of the statement, which closes the pipe.
    child
        .stdin
        .take()
        .ok_or("gh: no standard input")?
        .write_all(body.to_string().as_bytes())
        .map_err(|e| format!("gh: {e}"))?;
    let output = child.wait_with_output().map_err(|e| format!("gh: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "{method} {path}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    serde_json::from_slice(&output.stdout).map_err(|e| format!("{method} {path}: {e}"))
}

fn sha(value: &Value) -> std::result::Result<&str, String> {
    value["sha"].as_str().ok_or("GitHub gave no sha".into())
}

/// The commit's author is the publisher, never the person whose `gh` it is.
pub(crate) fn commit_body(tree: &str, at: &str) -> Value {
    let who = json!({"name": "aoe-ai-tournament",
        "email": "41898282+github-actions[bot]@users.noreply.github.com", "date": at});
    json!({"message": format!("AI tournament results of {at}"), "tree": tree, "parents": [],
        "author": who, "committer": who})
}

pub(crate) fn publish(results: &str, statistics: Option<&str>, at: &str) -> Result<()> {
    let file = |path: &str, content: &str| json!({"path": path, "mode": "100644", "type": "blob", "content": content});
    let mut files = vec![file("results.json", results), file("README.md", README)];
    files.extend(statistics.map(|content| file(super::statistics::NAME, content)));
    let tree = api("POST", "git/trees", &json!({ "tree": files }))?;
    let commit = api("POST", "git/commits", &commit_body(sha(&tree)?, at))?;
    let commit = sha(&commit)?;
    let moved = api(
        "PATCH",
        &format!("git/refs/heads/{BRANCH}"),
        &json!({"sha": commit, "force": true}),
    );
    if let Err(error) = moved {
        // The first time there is no branch to move; any other failure repeats here and is reported.
        api(
            "POST",
            "git/refs",
            &json!({"ref": format!("refs/heads/{BRANCH}"), "sha": commit}),
        )
        .map_err(|created| format!("{error}; {created}"))?;
    }
    Ok(())
}
