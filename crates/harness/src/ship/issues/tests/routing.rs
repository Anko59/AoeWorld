use super::*;

#[test]
fn game_paths_and_non_game_paths_file_under_their_own_area() {
    let config = Config::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
    for path in [
        "crates/simulation/src/lib.rs",
        "crates/core/src/lib.rs",
        "./crates/client/src/lib.rs",
        "crates/scenario/src/lib.rs",
        "crates/protocol/src/lib.rs",
        "crates/geodata/src/lib.rs",
        "crates/server/src/lib.rs",
        "crates/client/src/lib.rs",
        "crates/rendering/src/lib.rs",
        "crates/map/src/lib.rs",
        "crates/assets/src/lib.rs",
        "crates/sdk/src/lib.rs",
        "crates/sdk-python/src/lib.rs",
        "ai/model.py",
        "browser/tests/village/commands.play.spec.ts",
        "web/interface/hud.js",
    ] {
        assert_eq!(Config::review_area(path), "simulation", "{path}");
    }
    for path in [
        "crates/harness/src/main.rs",
        "gates/registry.json",
        ".github/workflows/ci.yml",
        "docs/issues.md",
        "crates/serverish/file.rs",
        "browser/playwright.config.ts",
        "crates/server/README.md",
        "ai/AGENTS.md",
        "web/dev/tools.js",
        "browser/tests/tooling/quarantine-reporter.spec.ts",
        "browser/tests/showcase/readiness.spec.ts",
    ] {
        assert_eq!(Config::review_area(path), "harness", "{path}");
    }
    assert_eq!(config.dev_ci, 1141);
}

#[test]
fn invalid_destinations_name_the_config_file() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("gates")).unwrap();
    for config in [
        r#"{"dev_ci":0}"#,
        r#"{"dev_ci":1141,"extra":1}"#,
        r#"{"game_review":575,"dev_ci":1141}"#,
    ] {
        std::fs::write(temp.path().join("gates/issues.json"), config).unwrap();
        let error = match Config::load(temp.path()) {
            Ok(_) => panic!("accepted {config}"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("gates/issues.json"));
    }
}
