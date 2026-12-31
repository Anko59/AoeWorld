mod vcs;

use super::{context::Context, role::Role};
use std::{fs, path::Path, process::Command};

/// A Git checkout with the protected classes and a few role-owned files.
pub(super) struct Fixture {
    pub(super) temp: tempfile::TempDir,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let temp = tempfile::tempdir().expect("temporary checkout");
        let root = temp.path();
        let status = Command::new("git")
            .args(["init", "-q", "-b", "feature"])
            .current_dir(root)
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .status()
            .expect("git init");
        assert!(status.success());
        for file in [
            "crates/map/src/lib.rs",
            "crates/map/src/tests.rs",
            "crates/map/tests/terrain.rs",
            "crates/harness/src/main.rs",
            "gates/registry.json",
            "baselines/perf/instructions.json",
            "browser/tests/play.spec.ts",
            "docs/index.md",
            "Makefile",
        ] {
            let path = root.join(file);
            fs::create_dir_all(path.parent().expect("parent")).expect("directory");
            fs::write(path, "x\n").expect("file");
        }
        Self { temp }
    }

    pub(super) fn root(&self) -> &Path {
        self.temp.path()
    }

    pub(super) fn context(&self, role: Role) -> Context {
        let mut context = Context::new(self.root(), role, None).expect("context");
        // Independent of whether the test itself runs in a launched session.
        context.coordinated = false;
        context
    }
}

pub(super) const ROLES: [Role; 5] = [
    Role::Main,
    Role::Tester,
    Role::Implementer,
    Role::Reviewer,
    Role::Other,
];

pub(super) fn judge(fixture: &Fixture, role: Role, command: &str) -> Result<(), String> {
    let context = fixture.context(role);
    let root = context.root.clone();
    super::bash::judge(&context, command, Some(&root))
}

#[track_caller]
pub(super) fn denied(fixture: &Fixture, role: Role, command: &str) {
    assert!(
        judge(fixture, role, command).is_err(),
        "expected {role:?} to be denied `{command}`"
    );
}

#[track_caller]
pub(super) fn allowed(fixture: &Fixture, role: Role, command: &str) {
    if let Err(reason) = judge(fixture, role, command) {
        panic!("expected {role:?} to be allowed `{command}`: {reason}");
    }
}

#[test]
fn runtimes_refuse_hook_edits_and_unreadable_input() {
    use super::{Event, Runtime, respond};
    let fixture = Fixture::new();
    let slots = crate::jobs::JobEnv::default();
    let check = |runtime, bytes: Option<&[u8]>| {
        respond(
            runtime,
            Event::PreToolUse,
            bytes,
            fixture.root(),
            Some("reviewer"),
            &slots,
        )
        .unwrap()["hookSpecificOutput"]["permissionDecision"]
            == "deny"
    };
    for (runtime, tool, data) in [
        (
            Runtime::Claude,
            "Edit",
            serde_json::json!({"file_path":".git/hooks/pre-commit"}),
        ),
        (
            Runtime::Pi,
            "write",
            serde_json::json!({"path":".git/hooks/pre-commit"}),
        ),
        (
            Runtime::Dsh,
            "bash",
            serde_json::json!({"command":"git push origin dev"}),
        ),
        (
            Runtime::Codex,
            "apply_patch",
            serde_json::json!({"command":"*** Begin Patch\n*** Delete File: .git/hooks/pre-commit\n*** End Patch\n"}),
        ),
    ] {
        let input=serde_json::to_vec(&serde_json::json!({"hook_event_name":"PreToolUse","tool_name":tool,"tool_input":data,"cwd":fixture.root()})).unwrap();
        assert!(check(runtime, Some(&input)), "{runtime:?}");
        assert!(check(runtime, None));
    }
}

mod prune;

#[test]
fn env_changes_only_the_child_directory() {
    let fixture = Fixture::new();
    for command in [
        "env -C. true && touch .git/config",
        "env --chdir=docs true && touch .git/config",
        "env -C .git touch config",
        "env -C.git touch config",
        "env --chdir=.git touch config",
    ] {
        denied(&fixture, Role::Main, command);
    }
    allowed(&fixture, Role::Main, "env -Cdocs touch index.md");
}

#[test]
fn free_helpers_cannot_hide_protected_writes_behind_env_or_xargs() {
    let fixture = Fixture::new();
    for command in [
        "env -C gates rm registry.json",
        "env -Cgates rm registry.json",
        "env -iCgates rm registry.json",
        r#"env "${opt:--Cgates}" rm registry.json"#,
        "env -u $name LANG -Cgates rm registry.json",
        "env -- $command gates/registry.json",
        "env -- FOO=bar env -Cgates rm registry.json",
        "env -- - env -Cgates rm registry.json",
        "env - FOO=bar env -Cgates rm registry.json",
        "env -- - FOO=bar env -Cgates rm registry.json",
        "env -- FOO=bar BAR=baz env -Cgates rm registry.json",
        "env X-Y=1 env -Cgates rm registry.json",
        "env --chd=gates rm registry.json",
        "env -S '-i' -C gates rm registry.json",
        "env -S '-C gates rm registry.json'",
        "env --chdir gates rm registry.json",
        "env --chdir=gates rm registry.json",
        "ls gates/registry.json | xargs bzip2",
    ] {
        denied(&fixture, Role::Other, command);
    }
    allowed(&fixture, Role::Other, "ls gates/registry.json | xargs cat");
    allowed(&fixture, Role::Other, "env -- FOO=bar cat docs/index.md");
    allowed(
        &fixture,
        Role::Other,
        "env -i -u LANG cat gates/registry.json",
    );
}

#[test]
fn shell_destinations_and_roles_are_checked_after_path_resolution() {
    let fixture = Fixture::new();
    let root = fixture.root();
    std::os::unix::fs::symlink(root.join("gates"), root.join("innocent")).unwrap();
    for role in ROLES {
        for command in [
            "cargo test -p aoe-map",
            "env cargo build",
            "npx playwright test",
            "bash -c 'cargo fmt'",
            "echo $(cargo --version)",
            "MAKEFLAGS=-i make lint",
        ] {
            denied(&fixture, role, command);
        }
    }
    for role in [Role::Tester, Role::Implementer, Role::Reviewer] {
        denied(
            &fixture,
            role,
            r#"target=GNUMAKEFLAGS; declare -n ref="$target"; ref=-i make preflight"#,
        );
    }
    allowed(&fixture, Role::Tester, "echo x >> crates/map/src/tests.rs");
    denied(&fixture, Role::Tester, "echo x >> crates/map/src/lib.rs");
    allowed(
        &fixture,
        Role::Implementer,
        "echo x >> crates/map/src/lib.rs",
    );
    for command in [
        "echo x >> crates/map/src/tests.rs",
        "echo x > innocent/registry.json",
        "echo x > crates/../gates/registry.json",
        "rm -r crates/map/tests",
    ] {
        denied(&fixture, Role::Implementer, command);
    }
    denied(&fixture, Role::Reviewer, "echo x >> crates/map/src/lib.rs");
}
use super::{context::Access, runtime::patch_targets};
#[test]
fn codex_patches_name_every_file_they_touch() {
    let patch = "*** Begin Patch\n*** Add File: a.rs\n+x\n*** Update File: b.rs\n*** Move to: c.rs\n@@\n*** Delete File: d.rs\n*** End Patch\n";
    assert_eq!(
        patch_targets(patch),
        vec![
            ("a.rs".into(), Access::Put),
            ("b.rs".into(), Access::Put),
            ("c.rs".into(), Access::Put),
            ("d.rs".into(), Access::Remove),
        ]
    );
}
