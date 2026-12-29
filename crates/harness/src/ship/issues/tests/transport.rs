use super::*;
use crate::ship::issues::test_stub::Stub;

#[test]
fn a_large_multibyte_comment_uses_the_real_shared_comment_process_path() {
    use std::io::Write;
    let title = "Large note";
    let stub = Stub::new(&serde_json::json!([{
        "number":12, "title":title, "body":marked_body("old", title).unwrap(),
        "labels":[{"name":"next"}],
        "html_url":"https://github.com/project/checkout/issues/12"
    }]));
    let note = "🦀".repeat(50_000);
    let outcome = Target::load(&stub.root)
        .unwrap()
        .file(&stub.root, title, &[], "body", &note)
        .unwrap();
    assert!(outcome.contains("commented"));
    assert!(stub.calls().contains("<--body-file>\n<->"));
    assert!(stub.bodies().contains(&note));
    writeln!(
        std::io::stdout(),
        "Shared comment process rehearsal: {} UTF-8 bytes delivered unchanged on stdin",
        note.len()
    )
    .unwrap();
}
