use super::{Request, publish, run};
use crate::ship::{
    Options, github, lock,
    stack::Parent,
    tests::{fixture, run as git_run},
};
use std::{fs, path::Path};

const BODY: &str = "Show the error and keep the editor open.";
const BAD: &str = " ";

fn request(body: &Path) -> Request<'_> {
    Request {
        body,
        title: None,
        title_required: false,
        video: None,
    }
}

fn write(root: &Path, text: &str) -> std::path::PathBuf {
    let path = root.join("body.md");
    fs::write(&path, text).unwrap();
    path
}

fn problems(root: &Path, request: &Request) -> String {
    run(root, request).expect_err("problems").to_string()
}

#[test]
fn a_missing_or_unreadable_video() {
    let (_temp, root) = fixture("true");
    let high = write(&root, BODY);
    let gone = root.join("gone.webm");
    let mut missing = request(&high);
    missing.video = Some(&gone);
    let message = problems(&root, &missing);
    assert!(message.contains("1 problem;"), "{message}");
    assert!(
        message.contains("SHIP_VIDEO") && message.contains("gone.webm"),
        "{message}"
    );
    fs::write(root.join("clip.webm"), "not a video").unwrap();
    let clip = root.join("clip.webm");
    let mut unreadable = request(&high);
    unreadable.video = Some(&clip);
    assert!(problems(&root, &unreadable).contains("is not a readable video"));
}

#[test]
fn the_title_is_checked_when_required_or_given() {
    let (_temp, root) = fixture("true");
    let body = write(&root, BODY);
    let mut needs = request(&body);
    needs.title_required = true;
    assert!(problems(&root, &needs).contains("needs SHIP_TITLE"));
    needs.title = Some("  ");
    assert!(problems(&root, &needs).contains("SHIP_TITLE is empty"));
    needs.title = Some("Fix it");
    assert!(run(&root, &needs).is_ok());
}

#[test]
fn an_unreadable_body_is_one_problem() {
    let (_temp, root) = fixture("true");
    let gone = root.join("nothing.md");
    assert!(problems(&root, &request(&gone)).contains("cannot be read"));
}

#[test]
fn make_ship_with_a_bad_description_stops_before_the_lock_and_the_gates() {
    let (_temp, root) = fixture("touch gate-ran");
    let options = Options {
        body_file: Some(write(&root, BAD)),
        title: Some("Fix it".into()),
        no_fetch: true,
        ..Options::default()
    };
    let error = publish(&root, &options).unwrap_err().to_string();
    assert!(error.contains("description: 1 problem"), "{error}");
    assert!(!root.join("gate-ran").exists(), "a gate ran");
    assert!(!lock::path(&root).unwrap().exists(), "the lock was taken");
}

fn open_pr(base: &str) -> github::OpenPr {
    serde_json::from_str(&format!(
        r#"{{"url":"https://github.com/o/r/pull/9","baseRefName":"{base}"}}"#
    ))
    .unwrap()
}

fn parent_pr(branch: &str) -> Parent {
    Parent {
        number: 7,
        branch: branch.into(),
        url: "https://github.com/o/r/pull/7".into(),
    }
}

/// The situation of a branch shipped to `base`, given the pull requests `gh` would list.
fn stand(
    root: &Path,
    base: &str,
    parent: Option<Parent>,
    own: Option<github::OpenPr>,
) -> github::Situation {
    github::situation_with(root, base, || Ok(parent), || Ok(own)).expect("situation")
}

#[test]
fn a_title_is_required_only_for_a_new_published_pull_request() {
    let (_temp, root) = fixture("true");
    git_run(&root, &["branch", "parent"]);
    // First ship to dev: required; an open pull request keeps its title.
    assert!(stand(&root, "dev", None, None).title_required());
    assert!(!stand(&root, "dev", None, Some(open_pr("dev"))).title_required());
    // Review ahead of a local parent without a pull request: nothing is published.
    assert!(!stand(&root, "parent", None, None).title_required());
    // Stacked on a parent that has its pull request: a new child needs a title.
    let child = stand(&root, "parent", Some(parent_pr("parent")), None);
    assert!(child.title_required() && !child.review_ahead);
    let open = stand(
        &root,
        "parent",
        Some(parent_pr("parent")),
        Some(open_pr("parent")),
    );
    assert!(!open.title_required());
}
