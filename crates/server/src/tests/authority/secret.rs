//! Where secrets come from and how they are compared. Randomness and timing are
//! no property of a few outputs, so these read the sources: one constructor of
//! tokens, one reader of the hosting secret.
use std::{fs, path::Path};

/// This crate's production sources: their paths and texts.
fn sources() -> Vec<(String, String)> {
    fn visit(directory: &Path, found: &mut Vec<(String, String)>) {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if path.is_dir() {
                if name != "tests" {
                    visit(&path, found);
                }
            } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
                let text = fs::read_to_string(&path).unwrap();
                found.push((path.display().to_string(), text));
            }
        }
    }
    let mut found = Vec::new();
    visit(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    found
}

/// One function reads the hosting secret a request presents, for every route,
/// and compares it with a `same_...` helper as tokens are, never with `==`.
#[test]
fn the_hosting_secret_is_read_once_and_compared_as_tokens_are() {
    let mut readers = Vec::new();
    for (path, text) in sources() {
        for (at, _) in text.match_indices(".get(ADMIN_TOKEN_HEADER)") {
            let rest = &text[at..];
            let end = rest.find("\n}").unwrap_or(rest.len());
            readers.push((path.clone(), rest[..end].to_owned()));
        }
    }
    let paths: Vec<_> = readers.iter().map(|(path, _)| path).collect();
    assert_eq!(readers.len(), 1, "the secret is read in {paths:?}");
    let (path, body) = &readers[0];
    assert!(!body.contains("=="), "{path}: `==` tells a guess's prefix");
    assert!(body.contains("same_"), "{path}: not compared as tokens are");
}
