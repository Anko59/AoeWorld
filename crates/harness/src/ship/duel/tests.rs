use super::*;
use crate::{
    agents::{Runtime, launch},
    ship::duel::runner,
};
use std::{collections::BTreeMap, time::Duration};

#[test]
fn bounded_task_and_configuration() {
    let temp = tempfile::tempdir().unwrap();
    let task = temp.path().join("task");
    fs::write(&task, "Task\nDetails").unwrap();
    assert_eq!(read_task(&task).unwrap(), "Task\nDetails");
    fs::write(&task, vec![b'x'; 65536]).unwrap();
    assert!(read_task(&task).is_ok());
    fs::write(&task, vec![b'x'; 65537]).unwrap();
    assert!(read_task(&task).unwrap_err().contains("64 KiB"));
    assert!(read_task(temp.path()).unwrap_err().contains("regular"));
    assert!(read_task(&temp.path().join("missing")).is_err());
    fs::write(&task, "\n").unwrap();
    assert!(read_task(&task).is_err());
    fs::write(&task, [255]).unwrap();
    assert!(read_task(&task).is_err());
    let config = |values: &[(&str, &str)]| {
        let map: BTreeMap<_, _> = values.iter().copied().collect();
        Options::from_env(|k| map.get(k).map(|s| s.to_string()))
    };
    assert!(config(&[]).unwrap_err().contains("required"));
    assert!(
        config(&[("CLAUDECODE", "1"), ("CODEX_THREAD_ID", "id")])
            .unwrap_err()
            .contains("ambiguous")
    );
    assert!(config(&[("CODEX_CI", "1"), ("CODEX_THREAD_ID", "id")]).is_ok());
    for runtime in ["claude", "codex", "pi"] {
        assert!(config(&[("DUEL_RUNTIME", runtime)]).is_ok());
    }
    for marker in [
        "CLAUDECODE",
        "CODEX_THREAD_ID",
        "CODEX_CI",
        "PI_CODING_AGENT",
    ] {
        assert!(config(&[(marker, "1")]).is_ok());
    }
    for (key, value) in [
        ("DUEL_RUNTIME", "dsh"),
        ("DUEL_RUNTIME", "bad"),
        ("DUEL_ROUNDS", "0"),
        ("DUEL_ROUNDS", "5"),
        ("DUEL_ROUNDS", "bad"),
        ("DUEL_BUDGET_MINUTES", "0"),
    ] {
        assert!(config(&[("DUEL_RUNTIME", "codex"), (key, value)]).is_err());
    }
    let options = config(&[
        ("DUEL_RUNTIME", "pi"),
        ("DUEL_MODEL", "p/m"),
        ("DUEL_EFFORT", "high"),
        ("DUEL_ROUNDS", "4"),
        ("DUEL_CHECK", "make test-unit"),
        ("DUEL_BUDGET_MINUTES", "2"),
    ])
    .unwrap();
    assert_eq!(options.rounds, 4);
    assert_eq!(options.budget, Duration::from_secs(120));
    assert_eq!(options.model.as_deref(), Some("p/m"));
    assert!(options.qualify.is_none());
    assert_eq!(options.qualify_budget, Duration::from_secs(45 * 60));
    assert_eq!(options.qualify_attempts, 2);
    let options = config(&[
        ("DUEL_RUNTIME", "pi"),
        ("DUEL_QUALIFY", "make preflight"),
        ("DUEL_QUALIFY_MINUTES", "3"),
        ("DUEL_QUALIFY_ATTEMPTS", "4"),
    ])
    .unwrap();
    assert_eq!(options.qualify.as_deref(), Some("make preflight"));
    assert_eq!(options.qualify_budget, Duration::from_secs(180));
    assert_eq!(options.qualify_attempts, 4);
    for (key, value) in [
        ("DUEL_QUALIFY_MINUTES", "0"),
        ("DUEL_QUALIFY_ATTEMPTS", "0"),
        ("DUEL_QUALIFY_ATTEMPTS", "6"),
        ("DUEL_QUALIFY_ATTEMPTS", "x"),
    ] {
        assert!(config(&[("DUEL_RUNTIME", "pi"), (key, value)]).is_err());
    }
}

#[test]
fn work_launch_has_hooks_writes_model_effort_and_no_smoke_limit() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join(".codex")).unwrap();
    fs::write(
        root.path().join(".codex/hooks.json"),
        r#"{"hooks":{"PreToolUse":[]}}"#,
    )
    .unwrap();
    fs::create_dir_all(root.path().join(".claude/agents")).unwrap();
    fs::write(root.path().join(".claude/agents/tester.md"), "tester").unwrap();
    for runtime in [Runtime::Claude, Runtime::Codex, Runtime::Pi] {
        let c = launch::work(
            runtime,
            root.path(),
            "tester",
            "task",
            Some("provider/model"),
            Some("high"),
        )
        .unwrap();
        let args: Vec<_> = c
            .get_args()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(
            args.contains(&"high".into())
                || args
                    .iter()
                    .any(|a| a.contains("model_reasoning_effort=\"high\""))
        );
        assert_eq!(c.get_current_dir(), Some(root.path()));
        assert!(
            c.get_envs()
                .any(|(k, v)| k == "AOE_AGENT_ROLE" && v.unwrap() == "tester")
        );
        assert_eq!(args.last().unwrap(), "task");
        match runtime {
            Runtime::Claude => {
                assert!(args.contains(&"--agent".into()));
                assert!(args.contains(&"200".into()));
                assert!(args.iter().any(|a| a.contains("Edit,Write")));
            }
            Runtime::Codex => {
                assert!(args.contains(&"danger-full-access".into()));
                assert!(args.iter().any(|a| a.starts_with("hooks.PreToolUse=")));
            }
            Runtime::Pi => {
                assert!(args.contains(&"--provider".into()));
                assert!(args.contains(&"-a".into()));
            }
            _ => unreachable!(),
        }
    }
    assert!(
        launch::work(Runtime::Dsh, root.path(), "tester", "task", None, None)
            .unwrap_err()
            .contains("not supported")
    );
    for runtime in [Runtime::Claude, Runtime::Pi] {
        assert!(launch::work(runtime, root.path(), "implementer", "task", None, None).is_ok());
    }
    assert!(
        launch::work(
            Runtime::Pi,
            root.path(),
            "tester",
            "task",
            Some("model"),
            None
        )
        .is_ok()
    );
    assert_eq!(
        runner::default_check("abc"),
        "make duel-check HARNESS_DUEL_BASE=abc"
    );
    assert_eq!(
        runner::default_check("def"),
        "make duel-check HARNESS_DUEL_BASE=def"
    );
    assert_eq!(
        runner::default_check("mixed"),
        "make duel-check HARNESS_DUEL_BASE=mixed"
    );
}

#[test]
fn runtime_last_reports_extract_assistant_text() {
    for (runtime, text) in [
        (Runtime::Claude, r#"{"result":"last report"}"#),
        (
            Runtime::Codex,
            r#"{"item":{"type":"agent_message","text":"last report"}}"#,
        ),
        (
            Runtime::Pi,
            r#"{"message":{"role":"assistant","content":[{"text":"last report"}]}}"#,
        ),
    ] {
        assert_eq!(runner::report(runtime, text), "last report");
    }
    assert_eq!(runner::report(Runtime::Dsh, "plain report"), "plain report");
}

#[test]
fn prompt_tails_are_bounded_at_utf8_boundaries() {
    let output = "界".repeat(10000);
    let tail = runner::bounded(&output);
    assert!(tail.len() <= 8000);
    assert!(output.ends_with(&tail));
    assert_eq!(runner::bounded("small"), "small");
}

#[test]
fn an_excerpt_drops_passing_test_lines_and_stays_bounded() {
    let mut output =
        String::from("Focused PASS: a::one, a::two\nPASS [ 0.1s] a one\ntest b ... ok\n");
    for n in 0..50 {
        output.push_str(&format!("line {n}\n"));
    }
    let excerpt = runner::excerpt(&output);
    assert_eq!(excerpt.lines().count(), 20);
    assert!(!excerpt.contains("PASS") && !excerpt.contains("... ok"));
    assert!(excerpt.ends_with("line 49"));
}

#[test]
fn a_planned_task_duels_one_round_unless_asked_for_more() {
    let config = |values: &[(&str, &str)]| {
        let map: BTreeMap<_, _> = values.iter().copied().collect();
        Options::from_env(|k| map.get(k).map(|s| s.to_string())).unwrap()
    };
    assert_eq!(config(&[("DUEL_RUNTIME", "pi")]).rounds, 2);
    assert_eq!(
        config(&[("DUEL_RUNTIME", "pi"), ("DUEL_ISSUE", "7")]).rounds,
        1
    );
    let more = config(&[
        ("DUEL_RUNTIME", "pi"),
        ("DUEL_ISSUE", "7"),
        ("DUEL_ROUNDS", "3"),
    ]);
    assert_eq!(more.rounds, 3);
    assert!(!more.no_trim);
    assert!(config(&[("DUEL_RUNTIME", "pi"), ("DUEL_TRIM", "0")]).no_trim);
}

#[test]
fn a_branch_ending_in_a_clean_tests_commit_resumes_at_the_implementer() {
    use crate::ship::tests::{fixture, run};
    let (_temp, root) = fixture("true");
    assert!(!tree::pending_tests(&root).unwrap(), "no tests commit yet");
    std::fs::create_dir_all(root.join("crates/x/tests")).unwrap();
    std::fs::write(root.join("crates/x/tests/t.rs"), "#[test]\nfn t() {}\n").unwrap();
    run(&root, &["add", "-A"]);
    run(
        &root,
        &["commit", "-qm", "duel: tests\n\nHarness-Phase: tests"],
    );
    assert!(tree::pending_tests(&root).unwrap());
    std::fs::write(root.join("crates/x/tests/t.rs"), "changed\n").unwrap();
    assert!(
        !tree::pending_tests(&root).unwrap(),
        "uncommitted changes are a kept round's business, not a resume"
    );
    run(&root, &["checkout", "--", "crates/x/tests/t.rs"]);
    std::fs::write(root.join("crates/x/src.rs"), "pub fn f() {}\n").unwrap();
    run(&root, &["add", "-A"]);
    run(
        &root,
        &[
            "commit",
            "-qm",
            "duel: impl\n\nHarness-Phase: implementation",
        ],
    );
    assert!(!tree::pending_tests(&root).unwrap(), "implemented already");
}
