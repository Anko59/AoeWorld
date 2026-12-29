use crate::ship::compare::bookmarks::Bookmarks;
use std::path::Path;

#[test]
fn the_checked_in_bookmarks_are_valid() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../qa/bookmarks.json");
    let text = std::fs::read_to_string(&path).expect("qa/bookmarks.json");
    let marks = Bookmarks::parse(&text).expect("valid");
    assert!(marks.select(None).expect("verified views").len() >= 3);
}
