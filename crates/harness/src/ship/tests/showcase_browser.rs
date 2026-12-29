#[test]
fn the_recorder_uses_the_browser_tests_webgpu_flags() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let flags = |text: &str, start: &str, end: &str| -> Vec<String> {
        let block = &text[text.find(start).unwrap()..];
        let block = &block[..block.find(end).unwrap()];
        block
            .split('"')
            .filter(|part| part.starts_with("--"))
            .map(str::to_owned)
            .collect()
    };
    let config = std::fs::read_to_string(root.join("browser/playwright.config.ts")).unwrap();
    let tests = flags(&config, "name: \"webgpu\"", "],");
    assert!(tests.len() >= 5, "{tests:?}");
    let ship = root.join("crates/harness/src/ship");
    for file in ["showcase/record.mjs", "compare/capture.mjs"] {
        let script = std::fs::read_to_string(ship.join(file)).unwrap();
        assert_eq!(flags(&script, "const WEBGPU_ARGS", "];"), tests, "{file}");
    }
}
