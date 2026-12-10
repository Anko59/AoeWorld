//! `make agent`: one headless Codex, pi or Claude agent with a role, a model and the project
//! hooks, for work a coordinating session delegates outside a duel. The role reaches every
//! hook through `AOE_AGENT_ROLE`, so a delegated agent is judged as that role and never as the
//! main session; the model key comes from the keyring (`launch::work`).
use super::{Runtime, launch, role::Role};
use crate::process::{Cancellation, capture_command};
use std::{fs, path::Path, time::Duration};

/// Roles a coordinator may hand out: never the main session.
const ROLES: &[&str] = &["tester", "implementer", "reviewer", "other"];

pub(crate) struct Request<'a> {
    pub(crate) runtime: Runtime,
    pub(crate) role: &'a str,
    pub(crate) prompt: &'a Path,
    pub(crate) model: Option<&'a str>,
    pub(crate) effort: Option<&'a str>,
    pub(crate) minutes: u64,
}

pub(crate) fn execute(root: &Path, request: &Request<'_>) -> Result<(), String> {
    if !super::main_session() {
        return Err("make agent belongs to the main session: agents do not launch agents".into());
    }
    if !ROLES.contains(&request.role) || Role::from_agent(Some(request.role)) == Role::Main {
        return Err(format!(
            "AGENT_ROLE must be one of {}: a delegated agent is never the main session",
            ROLES.join(", ")
        ));
    }
    if request.runtime == Runtime::Dsh {
        return Err("dsh is not supported yet for make agent".into());
    }
    let prompt = fs::read_to_string(request.prompt)
        .map_err(|e| format!("AGENT_PROMPT {}: {e}", request.prompt.display()))?;
    let command = launch::work(
        request.runtime,
        root,
        request.role,
        &prompt,
        request.model,
        request.effort,
    )?;
    eprintln!(
        "agent: launching {} {} (budget {} min)",
        request.runtime.label(),
        request.role,
        request.minutes
    );
    let budget = Duration::from_secs(request.minutes.saturating_mul(60));
    let captured = capture_command(command, budget, &Cancellation::default());
    let output = String::from_utf8_lossy(&captured.stdout);
    let logs = root.join(".cache/agents");
    fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let log = logs.join(format!("{}-{stamp}.jsonl", request.role));
    fs::write(
        &log,
        format!("{output}\n{}", String::from_utf8_lossy(&captured.stderr)),
    )
    .map_err(|e| e.to_string())?;
    let report = launch::final_message(request.runtime, &output)
        .unwrap_or_else(|| "(the agent printed no final message)".into());
    println!(
        "{report}\n\nexit: {:?}; full log: {}",
        captured.exit,
        log.display()
    );
    if matches!(captured.exit, crate::process::CaptureExit::Success) {
        Ok(())
    } else {
        Err(format!("the agent did not finish: {:?}", captured.exit))
    }
}
