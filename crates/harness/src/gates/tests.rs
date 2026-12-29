use super::*;

fn registry() -> Registry {
    Registry::parse(include_bytes!("../../../../gates/registry.json")).expect("registry")
}
fn classify(paths: &[String]) -> Impact {
    super::classify(&registry(), paths)
}
#[test]
fn unknown_and_shared_paths_select_relevant_suites() {
    let static_only = BTreeSet::from(["static".into(), "docs".into()]);
    for path in ["docs/testing.md", "README.md", "LICENSE", "THIRD_PARTY.md"] {
        assert_eq!(classify(&[path.into()]).suites, static_only, "{path}");
    }
    assert_eq!(
        classify(&["Cargo.lock".into()]).suites.len(),
        registry().suites.len()
    );
    assert_eq!(
        classify(&["crates/assets/src/slp.rs".into()]).suites,
        BTreeSet::from([
            "static".into(),
            "native".into(),
            "assets".into(),
            "browser".into(),
            "performance".into()
        ])
    );
    let runtime = BTreeSet::from([
        "static".into(),
        "native".into(),
        "browser".into(),
        "performance".into(),
    ]);
    for path in [
        "browser/tests/lab.spec.ts",
        "web/index.html",
        "crates/client/src/web.rs",
        "crates/rendering/src/lib.rs",
        "crates/server/src/lib.rs",
        "crates/core/src/lib.rs",
        "crates/scenario/src/lib.rs",
        "crates/simulation/src/lib.rs",
        "crates/protocol/src/lib.rs",
    ] {
        let mut expected = runtime.clone();
        if path.starts_with("crates/")
            && !path.starts_with("crates/client/")
            && !path.starts_with("crates/rendering/")
        {
            expected.insert("gameplay".into());
        }
        assert_eq!(classify(&[path.into()]).suites, expected, "{path}");
    }
    assert_eq!(classify(&[]).suites.len(), registry().suites.len());
}

#[test]
fn documentation_gate_rejects_drift_and_missing_local_links() {
    let temp = tempfile::tempdir().expect("directory");
    let root = temp.path();
    fs::create_dir_all(root.join("gates")).expect("gates");
    fs::create_dir_all(root.join("docs/nested")).expect("docs");
    fs::create_dir_all(root.join("crates/example")).expect("crates");
    fs::write(
        root.join("gates/registry.json"),
        include_bytes!("../../../../gates/registry.json"),
    )
    .expect("fixture registry");
    let registry =
        parse(&fs::read(root.join("gates/registry.json")).expect("registry")).expect("parsed");
    fs::write(root.join("docs/gates.md"), table(&registry)).expect("generated docs");
    fs::write(
        root.join("docs/nested/guide.md"),
        "[gates](../gates.md) [web](https://example.com) [heading](#top)",
    )
    .expect("guide");
    fs::write(root.join("gates/flaky.json"), "[]").expect("quarantine");
    docs_check(root).expect("valid docs");
    fs::write(root.join("docs/nested/guide.md"), "[missing](gone.md)").expect("broken link");
    assert!(docs_check(root).is_err());
    fs::write(root.join("docs/nested/guide.md"), "[gates](../gates.md)").expect("repaired link");
    fs::write(root.join("docs/gates.md"), "stale").expect("drifted docs");
    assert!(docs_check(root).is_err());
}

#[test]
fn unknown_markdown_and_protected_instructions_select_everything() {
    for path in [
        "unknown/notes.md",
        "AGENTS.md",
        "crates/map/AGENTS.md",
        "skills/harness-ci/SKILL.md",
        "crates/harness/notes.md",
        ".github/instructions.md",
    ] {
        assert_eq!(
            classify(&[path.into()]).suites.len(),
            registry().suites.len(),
            "{path}"
        );
    }
}

#[test]
fn impact_accepts_git_base_and_rejects_unknown_ref() {
    impact(Some("HEAD"), Vec::new()).expect("known base");
    assert!(impact(Some("this-ref-does-not-exist"), Vec::new()).is_err());
}
