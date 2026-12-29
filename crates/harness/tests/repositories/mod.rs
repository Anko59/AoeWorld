//! CLI tests with disposable Git repositories.
mod agent_hook_cli;
mod hooks_cli;
mod release_cli;
mod scopes_cli;
mod ship_cli;
mod suspend_cli;

use std::{path::Path, process::Command};

// Fixtures own their Git context. Tests inject any foreign environment afterwards.
fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        if name.as_encoded_bytes().starts_with(b"GIT_") {
            command.env_remove(name);
        }
    }
    command
}

fn git_command(root: &Path) -> Command {
    let mut git = command("git");
    git.current_dir(root).args([
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=fixture@example.invalid",
        "-c",
        "commit.gpgsign=false",
    ]);
    git
}

pub(super) fn git(root: &Path, args: &[&str]) -> String {
    let output = git_command(root).args(args).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end_matches('\n')
        .to_owned()
}
