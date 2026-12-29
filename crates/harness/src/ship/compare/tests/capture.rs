use super::parse;
use crate::ship::compare::{
    bookmarks::Bookmark,
    capture::refusal,
    report::{Camera, Capture},
    settle::Sample,
};

const HASH: &str = "ab12";

fn bookmark(renderer: &str) -> Bookmark {
    let text = format!(
        r#"{{"name": "alps", "map": "france", "x": 17109, "y": 9921, "zoom": 1, "renderer": "{renderer}"}}"#
    );
    parse(&[text]).expect("file").bookmarks.remove(0)
}

fn settled(renderer: &str, map_hash: &str) -> Capture {
    Capture {
        camera: Some(Camera {
            x: 17109.0,
            y: 9921.0,
            zoom: 1.0,
        }),
        history: vec![
            Sample {
                at: 0,
                pending: 0,
                failed: 0,
                frame: 9,
            },
            Sample {
                at: 1500,
                pending: 0,
                failed: 0,
                frame: 9,
            },
        ],
        renderer: Some(renderer.into()),
        map_hash: Some(map_hash.into()),
        ..Capture::default()
    }
}

#[test]
fn a_renderer_that_differs_from_the_bookmark_is_refused_naming_both() {
    let reason = refusal(&bookmark("webgl2"), HASH, &settled("webgpu", HASH)).expect("refused");
    assert!(
        reason.contains("webgl2") && reason.contains("webgpu"),
        "{reason}"
    );
}

#[test]
fn a_map_other_than_the_package_asked_for_is_refused() {
    let reason = refusal(&bookmark("webgpu"), HASH, &settled("webgpu", "cd34")).expect("refused");
    assert!(reason.contains("cd34") && reason.contains(HASH), "{reason}");
}
