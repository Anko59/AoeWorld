use super::super::metrics::{class, comment_lines, scan_rust};
#[test]
fn paths_fall_into_metric_classes() {
    assert_eq!(class("crates/map/src/lib.rs"), "production");
    assert_eq!(class("crates/map/src/tests.rs"), "tests");
    assert_eq!(class("crates/harness/src/ship/mod.rs"), "harness");
    // Harness test files count as tests, not as harness lines (#170 review).
    assert_eq!(class("crates/harness/src/agents/tests/bash.rs"), "tests");
    assert_eq!(class("crates/harness/src/ship/metrics/tests.rs"), "tests");
    assert_eq!(class("crates/harness/tests/policy.rs"), "tests");
    assert_eq!(class(".claude/settings.json"), "harness");
    assert_eq!(class("docs/review.md"), "docs");
    assert_eq!(class("Cargo.toml"), "config");
}

#[test]
fn comment_density_ignores_markers_inside_regular_and_raw_strings() {
    let source = r####"let glob = "src/*";
let next = 1;
let ordinary = "/* marker */";
let raw = r#"/* raw marker */"#;
let raw_hashes = r###"src/* and // markers"###;
// a real comment
let done = true;
"####;
    assert_eq!(comment_lines(source), 1);
}

#[test]
fn lexer_handles_lifetimes_chars_and_attributes_only_in_code() {
    let source = r####"fn f<'a, /* note */ 'b>() { let s = "it's"; }
const FIXTURE: &str = r#"
#[test]
fn fake() {}
"#;
// #[test]
/*
#[test]
*/
#[test]
fn real() {}
let apostrophe = '\'';
"####;
    let (_, comments, attributes) = scan_rust(source);
    assert_eq!(comments, 5);
    assert_eq!(attributes, 1);
    assert_eq!(
        comment_lines("fn f<'a>() { /* comment */ let s = \"it's\"; }"),
        1
    );
    assert_eq!(comment_lines("fn f<'a, /* note */ 'b>() {}"), 1);
    let escaped_newline = scan_rust("let text = \"body\\\n#[test]\n\";\n");
    assert_eq!(escaped_newline.0, 3);
    assert_eq!(escaped_newline.2, 0);
}
